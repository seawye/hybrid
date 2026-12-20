//! [`Component`]: a text component built in code, written as Vanilla's JSON.

use std::fmt::Write as _;

use super::{Text, push_json_string};
use crate::Uuid;
use crate::color::Color;

/// The colour of a text: one of the 16 named colours, or any RGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextColor {
    rgb: Color,
    name: Option<&'static str>,
}

macro_rules! named_colors {
    ($( $konst:ident = $name:literal, $rgb:literal; )*) => {
        impl TextColor {
            $(
                #[doc = concat!("`", $name, "`.")]
                pub const $konst: TextColor = TextColor { rgb: Color::rgb($rgb), name: Some($name) };
            )*
            /// The 16 named colours, in the order of their legacy codes (`0`–`f`).
            pub const NAMED: [TextColor; 16] = [$(TextColor::$konst),*];
        }
    };
}

named_colors! {
    BLACK = "black", 0x00_0000;
    DARK_BLUE = "dark_blue", 0x00_00AA;
    DARK_GREEN = "dark_green", 0x00_AA00;
    DARK_AQUA = "dark_aqua", 0x00_AAAA;
    DARK_RED = "dark_red", 0xAA_0000;
    DARK_PURPLE = "dark_purple", 0xAA_00AA;
    GOLD = "gold", 0xFF_AA00;
    GRAY = "gray", 0xAA_AAAA;
    DARK_GRAY = "dark_gray", 0x55_5555;
    BLUE = "blue", 0x55_55FF;
    GREEN = "green", 0x55_FF55;
    AQUA = "aqua", 0x55_FFFF;
    RED = "red", 0xFF_5555;
    LIGHT_PURPLE = "light_purple", 0xFF_55FF;
    YELLOW = "yellow", 0xFF_FF55;
    WHITE = "white", 0xFF_FFFF;
}

impl TextColor {
    /// Any RGB colour; the value of a named colour is that named colour (as in Adventure).
    #[must_use]
    pub const fn rgb(rgb: Color) -> TextColor {
        let mut i = 0;
        while i < TextColor::NAMED.len() {
            if TextColor::NAMED[i].rgb.value() == rgb.value() {
                return TextColor::NAMED[i];
            }
            i += 1;
        }
        TextColor { rgb, name: None }
    }

    /// A named colour (`gold`); `None` for other names.
    pub fn named(name: &str) -> Option<TextColor> {
        TextColor::NAMED.into_iter().find(|c| c.name == Some(name))
    }

    /// A named colour or `#RRGGBB`, as a text's `color` names it.
    pub fn parse(text: &str) -> Option<TextColor> {
        if text.starts_with('#') {
            Color::hex(text).map(TextColor::rgb)
        } else {
            TextColor::named(text)
        }
    }

    /// Its RGB value.
    pub const fn color(self) -> Color {
        self.rgb
    }

    /// Its name, for the 16 named colours.
    pub const fn name(self) -> Option<&'static str> {
        self.name
    }

    /// As JSON names it: the name, or `#RRGGBB`.
    pub(crate) fn json_name(self) -> String {
        match self.name {
            Some(name) => name.to_owned(),
            None => format!("#{:06X}", self.rgb.value()),
        }
    }
}

impl From<Color> for TextColor {
    fn from(rgb: Color) -> TextColor {
        TextColor::rgb(rgb)
    }
}

/// A decoration of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Decoration {
    /// Changing random characters.
    Obfuscated,
    /// Bold.
    Bold,
    /// Struck through.
    Strikethrough,
    /// Underlined.
    Underlined,
    /// Italic.
    Italic,
}

impl Decoration {
    /// All decorations.
    pub const ALL: [Decoration; 5] = [
        Decoration::Obfuscated,
        Decoration::Bold,
        Decoration::Strikethrough,
        Decoration::Underlined,
        Decoration::Italic,
    ];

    /// Its name in JSON and markup.
    pub const fn name(self) -> &'static str {
        match self {
            Decoration::Obfuscated => "obfuscated",
            Decoration::Bold => "bold",
            Decoration::Strikethrough => "strikethrough",
            Decoration::Underlined => "underlined",
            Decoration::Italic => "italic",
        }
    }

    pub(crate) const fn index(self) -> usize {
        match self {
            Decoration::Obfuscated => 0,
            Decoration::Bold => 1,
            Decoration::Strikethrough => 2,
            Decoration::Underlined => 3,
            Decoration::Italic => 4,
        }
    }
}

/// What clicking a text does.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ClickEvent {
    /// Opens an `http`/`https` link after asking.
    OpenUrl(String),
    /// Runs a command (`/spawn`) or sends a chat message.
    RunCommand(String),
    /// Puts a command into the chat field.
    SuggestCommand(String),
    /// Turns to a page of a book.
    ChangePage(i32),
    /// Copies a text to the clipboard.
    CopyToClipboard(String),
    /// Sends a custom click to the server (`event::PlayerCustomClick`), with an optional SNBT
    /// payload.
    Custom {
        /// Its id (`myplugin:accept`).
        id: String,
        /// The payload as SNBT.
        payload: Option<String>,
    },
}

/// What hovering over a text shows.
#[derive(Clone, Debug, PartialEq)]
pub enum HoverEvent {
    /// A text.
    ShowText(Box<Component>),
    /// An item's tooltip.
    ShowItem {
        /// The item type (`minecraft:diamond_sword`).
        id: String,
        /// The count.
        count: i32,
        /// Data components as `(name, SNBT)`.
        components: Vec<(String, String)>,
    },
    /// An entity's type, id and name.
    ShowEntity {
        /// The entity type (`minecraft:zombie`).
        kind: String,
        /// Its UUID (most significant bits first).
        uuid: u128,
        /// Its name.
        name: Option<Box<Component>>,
    },
}

impl HoverEvent {
    /// Shows a text.
    pub fn text(text: impl Into<Component>) -> HoverEvent {
        HoverEvent::ShowText(Box::new(text.into()))
    }

    /// Shows an item type's tooltip.
    pub fn item(id: impl Into<String>, count: i32) -> HoverEvent {
        HoverEvent::ShowItem {
            id: id.into(),
            count,
            components: Vec::new(),
        }
    }

    /// Shows an entity.
    pub fn entity(kind: impl Into<String>, uuid: Uuid, name: Option<Component>) -> HoverEvent {
        HoverEvent::ShowEntity {
            kind: kind.into(),
            uuid: (u128::from(uuid.hi) << 64) | u128::from(uuid.lo),
            name: name.map(Box::new),
        }
    }
}

/// Where an NBT component reads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum NbtSource {
    /// A block entity at `x y z` (also relative `~ ~1 ~`).
    Block(String),
    /// The first entity a selector finds.
    Entity(String),
    /// A command storage (`myplugin:data`).
    Storage(String),
}

/// A player head shown in a text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Head {
    /// The viewer's own head.
    Viewer,
    /// The head of a player name.
    Name(String),
    /// The head of a player id (most significant bits first).
    Id(u128),
    /// A skin texture (`minecraft:entity/player/wide/steve`).
    Texture(String),
}

/// What a component shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Content {
    Text(String),
    Translatable {
        key: String,
        fallback: Option<String>,
        args: Vec<Component>,
    },
    Keybind(String),
    Score {
        name: String,
        objective: String,
    },
    Selector {
        pattern: String,
        separator: Option<Box<Component>>,
    },
    Nbt {
        path: String,
        source: NbtSource,
        interpret: bool,
        separator: Option<Box<Component>>,
    },
    Sprite {
        atlas: Option<String>,
        sprite: String,
    },
    Head {
        head: Head,
        hat: bool,
    },
}

/// How a component looks and acts; unset parts come from its parent.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Style {
    pub(crate) color: Option<TextColor>,
    pub(crate) shadow: Option<u32>,
    pub(crate) decorations: [Option<bool>; 5],
    pub(crate) click: Option<ClickEvent>,
    pub(crate) hover: Option<HoverEvent>,
    pub(crate) insertion: Option<String>,
    pub(crate) font: Option<String>,
}

impl Style {
    /// Takes every part `self` lacks from `parent` (`merge(.., IF_ABSENT_ON_TARGET)`).
    pub(crate) fn merged(&self, parent: &Style) -> Style {
        let mut out = self.clone();
        out.color = out.color.or(parent.color);
        out.shadow = out.shadow.or(parent.shadow);
        for (d, p) in out.decorations.iter_mut().zip(parent.decorations) {
            *d = d.or(p);
        }
        if out.click.is_none() {
            out.click.clone_from(&parent.click);
        }
        if out.hover.is_none() {
            out.hover.clone_from(&parent.hover);
        }
        if out.insertion.is_none() {
            out.insertion.clone_from(&parent.insertion);
        }
        if out.font.is_none() {
            out.font.clone_from(&parent.font);
        }
        out
    }

    /// Drops every part equal to `parent`'s (`unmerge`).
    pub(crate) fn unmerged(&self, parent: &Style) -> Style {
        let mut out = self.clone();
        if out.font == parent.font {
            out.font = None;
        }
        if out.color == parent.color {
            out.color = None;
        }
        if out.shadow == parent.shadow {
            out.shadow = None;
        }
        for (d, p) in out.decorations.iter_mut().zip(parent.decorations) {
            if *d == p {
                *d = None;
            }
        }
        if out.click == parent.click {
            out.click = None;
        }
        if out.hover == parent.hover {
            out.hover = None;
        }
        if out.insertion == parent.insertion {
            out.insertion = None;
        }
        out
    }
}

/// A text component: what it shows (text, a translation, a key binding, a score, ...), how it
/// looks and acts (colour, decorations, click and hover), and child components that inherit
/// its style. Becomes a [`Text`] with `Text::from` or `into()`.
///
/// ```no_run
/// # use hybrid_plugin::prelude::*;
/// # use hybrid_plugin::{ClickEvent, HoverEvent, TextColor};
/// let link = Component::text("Rules")
///     .color(TextColor::GOLD)
///     .underlined()
///     .click(ClickEvent::RunCommand("/rules".into()))
///     .hover(HoverEvent::text("Read the rules"));
/// let line: Text = Component::text("Read the ").append(link).into();
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub(crate) content: Content,
    pub(crate) style: Style,
    pub(crate) children: Vec<Component>,
}

impl Default for Component {
    fn default() -> Component {
        Component::empty()
    }
}

impl Component {
    fn of(content: Content) -> Component {
        Component {
            content,
            style: Style::default(),
            children: Vec::new(),
        }
    }

    /// An empty text.
    #[must_use]
    pub fn empty() -> Component {
        Component::text("")
    }

    /// A line break.
    #[must_use]
    pub fn newline() -> Component {
        Component::text("\n")
    }

    /// A text.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Component {
        Component::of(Content::Text(text.into()))
    }

    /// A translation the client shows in its language (`block.minecraft.stone`).
    #[must_use]
    pub fn translatable(key: impl Into<String>) -> Component {
        Component::of(Content::Translatable {
            key: key.into(),
            fallback: None,
            args: Vec::new(),
        })
    }

    /// The key bound to a control (`key.jump`).
    #[must_use]
    pub fn keybind(key: impl Into<String>) -> Component {
        Component::of(Content::Keybind(key.into()))
    }

    /// A score of a holder (a name, `*` for the viewer, or a selector) in an objective.
    #[must_use]
    pub fn score(holder: impl Into<String>, objective: impl Into<String>) -> Component {
        Component::of(Content::Score {
            name: holder.into(),
            objective: objective.into(),
        })
    }

    /// The names of the entities a selector finds (`@p`).
    #[must_use]
    pub fn selector(pattern: impl Into<String>) -> Component {
        Component::of(Content::Selector {
            pattern: pattern.into(),
            separator: None,
        })
    }

    /// Values at an NBT path of a block entity, entity or storage.
    #[must_use]
    pub fn nbt(path: impl Into<String>, source: NbtSource) -> Component {
        Component::of(Content::Nbt {
            path: path.into(),
            source,
            interpret: false,
            separator: None,
        })
    }

    /// A sprite of an atlas (`None`: the block atlas), shown as a glyph.
    #[must_use]
    pub fn sprite(atlas: Option<&str>, sprite: impl Into<String>) -> Component {
        Component::of(Content::Sprite {
            atlas: atlas.map(str::to_owned),
            sprite: sprite.into(),
        })
    }

    /// A player head shown as a glyph, with its hat layer.
    #[must_use]
    pub fn head(head: Head) -> Component {
        Component::of(Content::Head { head, hat: true })
    }

    /// Its colour.
    #[must_use]
    pub fn color(mut self, color: impl Into<TextColor>) -> Component {
        self.style.color = Some(color.into());
        self
    }

    /// Its shadow colour as `0xAARRGGBB` (0: no shadow).
    #[must_use]
    pub fn shadow_color(mut self, argb: u32) -> Component {
        self.style.shadow = Some(argb);
        self
    }

    /// Turns a decoration on or off (off also for children that would inherit it).
    #[must_use]
    pub fn decoration(mut self, decoration: Decoration, on: bool) -> Component {
        if let Some(d) = self.style.decorations.get_mut(decoration.index()) {
            *d = Some(on);
        }
        self
    }

    /// Bold.
    #[must_use]
    pub fn bold(self) -> Component {
        self.decoration(Decoration::Bold, true)
    }

    /// Italic.
    #[must_use]
    pub fn italic(self) -> Component {
        self.decoration(Decoration::Italic, true)
    }

    /// Underlined.
    #[must_use]
    pub fn underlined(self) -> Component {
        self.decoration(Decoration::Underlined, true)
    }

    /// Struck through.
    #[must_use]
    pub fn strikethrough(self) -> Component {
        self.decoration(Decoration::Strikethrough, true)
    }

    /// Obfuscated.
    #[must_use]
    pub fn obfuscated(self) -> Component {
        self.decoration(Decoration::Obfuscated, true)
    }

    /// What a click does.
    #[must_use]
    pub fn click(mut self, click: ClickEvent) -> Component {
        self.style.click = Some(click);
        self
    }

    /// What hovering shows.
    #[must_use]
    pub fn hover(mut self, hover: HoverEvent) -> Component {
        self.style.hover = Some(hover);
        self
    }

    /// The text a shift-click puts into the chat field.
    #[must_use]
    pub fn insertion(mut self, insertion: impl Into<String>) -> Component {
        self.style.insertion = Some(insertion.into());
        self
    }

    /// Its font (`minecraft:uniform`).
    #[must_use]
    pub fn font(mut self, font: impl Into<String>) -> Component {
        self.style.font = Some(font.into());
        self
    }

    /// Adds a child.
    #[must_use]
    pub fn append(mut self, child: impl Into<Component>) -> Component {
        self.children.push(child.into());
        self
    }

    /// Adds children.
    #[must_use]
    pub fn children<C: Into<Component>>(
        mut self,
        children: impl IntoIterator<Item = C>,
    ) -> Component {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }

    /// A translation's arguments (`%s` in the translation).
    #[must_use]
    pub fn args<C: Into<Component>>(mut self, args: impl IntoIterator<Item = C>) -> Component {
        if let Content::Translatable { args: a, .. } = &mut self.content {
            a.extend(args.into_iter().map(Into::into));
        }
        self
    }

    /// A translation's text for clients that lack its key.
    #[must_use]
    pub fn fallback(mut self, fallback: impl Into<String>) -> Component {
        if let Content::Translatable { fallback: f, .. } = &mut self.content {
            *f = Some(fallback.into());
        }
        self
    }

    /// What a selector or NBT component puts between several values.
    #[must_use]
    pub fn separator(mut self, separator: impl Into<Component>) -> Component {
        match &mut self.content {
            Content::Selector { separator: s, .. } | Content::Nbt { separator: s, .. } => {
                *s = Some(Box::new(separator.into()));
            }
            _ => {}
        }
        self
    }

    /// Whether an NBT component reads its values as text components.
    #[must_use]
    pub fn interpret(mut self, interpret: bool) -> Component {
        if let Content::Nbt { interpret: i, .. } = &mut self.content {
            *i = interpret;
        }
        self
    }

    /// Whether a head shows its hat layer.
    #[must_use]
    pub fn hat(mut self, hat: bool) -> Component {
        if let Content::Head { hat: h, .. } = &mut self.content {
            *h = hat;
        }
        self
    }

    /// The component as Vanilla's JSON.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    pub(crate) fn write_json(&self, out: &mut String) {
        out.push('{');
        let mut first = true;
        let mut key = |out: &mut String, k: &str| {
            if !first {
                out.push(',');
            }
            first = false;
            push_json_string(out, k);
            out.push(':');
        };
        self.write_content(out, &mut key);
        write_style(&self.style, out, &mut key);
        if !self.children.is_empty() {
            key(out, "extra");
            write_list(out, &self.children);
        }
        out.push('}');
    }

    fn write_content(&self, out: &mut String, key: &mut impl FnMut(&mut String, &str)) {
        match &self.content {
            Content::Text(text) => {
                key(out, "text");
                push_json_string(out, text);
            }
            Content::Translatable {
                key: k,
                fallback,
                args,
            } => {
                key(out, "translate");
                push_json_string(out, k);
                if let Some(fallback) = fallback {
                    key(out, "fallback");
                    push_json_string(out, fallback);
                }
                if !args.is_empty() {
                    key(out, "with");
                    write_list(out, args);
                }
            }
            Content::Keybind(k) => {
                key(out, "keybind");
                push_json_string(out, k);
            }
            Content::Score { name, objective } => {
                key(out, "score");
                out.push_str("{\"name\":");
                push_json_string(out, name);
                out.push_str(",\"objective\":");
                push_json_string(out, objective);
                out.push('}');
            }
            Content::Selector { pattern, separator } => {
                key(out, "selector");
                push_json_string(out, pattern);
                write_separator(out, key, separator.as_deref());
            }
            Content::Nbt {
                path,
                source,
                interpret,
                separator,
            } => {
                key(out, "nbt");
                push_json_string(out, path);
                if *interpret {
                    key(out, "interpret");
                    out.push_str("true");
                }
                write_separator(out, key, separator.as_deref());
                let (k, v) = match source {
                    NbtSource::Block(v) => ("block", v),
                    NbtSource::Entity(v) => ("entity", v),
                    NbtSource::Storage(v) => ("storage", v),
                };
                key(out, k);
                push_json_string(out, v);
            }
            Content::Sprite { atlas, sprite } => {
                key(out, "type");
                out.push_str("\"object\"");
                if let Some(atlas) = atlas {
                    key(out, "atlas");
                    push_json_string(out, atlas);
                }
                key(out, "sprite");
                push_json_string(out, sprite);
            }
            Content::Head { head, hat } => {
                key(out, "type");
                out.push_str("\"object\"");
                key(out, "player");
                match head {
                    Head::Viewer => out.push_str("{}"),
                    Head::Name(name) => {
                        out.push_str("{\"name\":");
                        push_json_string(out, name);
                        out.push('}');
                    }
                    Head::Id(id) => {
                        out.push_str("{\"id\":");
                        write_uuid(out, *id);
                        out.push('}');
                    }
                    Head::Texture(texture) => {
                        out.push_str("{\"texture\":");
                        push_json_string(out, texture);
                        out.push('}');
                    }
                }
                if !hat {
                    key(out, "hat");
                    out.push_str("false");
                }
            }
        }
    }
}

fn write_separator(
    out: &mut String,
    key: &mut impl FnMut(&mut String, &str),
    separator: Option<&Component>,
) {
    if let Some(separator) = separator {
        key(out, "separator");
        separator.write_json(out);
    }
}

fn write_list(out: &mut String, components: &[Component]) {
    out.push('[');
    for (i, c) in components.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        c.write_json(out);
    }
    out.push(']');
}

fn write_uuid(out: &mut String, uuid: u128) {
    let b = uuid.to_be_bytes();
    out.push('[');
    let (words, _) = b.as_chunks::<4>();
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let word = i32::from_be_bytes(*w);
        let _ = write!(out, "{word}");
    }
    out.push(']');
}

fn write_style(style: &Style, out: &mut String, key: &mut impl FnMut(&mut String, &str)) {
    if let Some(color) = style.color {
        key(out, "color");
        push_json_string(out, &color.json_name());
    }
    if let Some(shadow) = style.shadow {
        key(out, "shadow_color");
        let _ = write!(out, "{}", shadow.cast_signed());
    }
    for d in [
        Decoration::Bold,
        Decoration::Italic,
        Decoration::Underlined,
        Decoration::Strikethrough,
        Decoration::Obfuscated,
    ] {
        if let Some(Some(on)) = style.decorations.get(d.index()) {
            key(out, d.name());
            out.push_str(if *on { "true" } else { "false" });
        }
    }
    if let Some(insertion) = &style.insertion {
        key(out, "insertion");
        push_json_string(out, insertion);
    }
    if let Some(click) = &style.click {
        key(out, "click_event");
        write_click(out, click);
    }
    if let Some(hover) = &style.hover {
        key(out, "hover_event");
        write_hover(out, hover);
    }
    if let Some(font) = &style.font {
        key(out, "font");
        push_json_string(out, font);
    }
}

fn write_click(out: &mut String, click: &ClickEvent) {
    let (action, field, value) = match click {
        ClickEvent::OpenUrl(url) => ("open_url", "url", url),
        ClickEvent::RunCommand(c) => ("run_command", "command", c),
        ClickEvent::SuggestCommand(c) => ("suggest_command", "command", c),
        ClickEvent::CopyToClipboard(v) => ("copy_to_clipboard", "value", v),
        ClickEvent::ChangePage(page) => {
            let _ = write!(out, "{{\"action\":\"change_page\",\"page\":{page}}}");
            return;
        }
        ClickEvent::Custom { id, payload } => {
            out.push_str("{\"action\":\"custom\",\"id\":");
            push_json_string(out, id);
            if let Some(payload) = payload {
                out.push_str(",\"payload\":");
                super::snbt::to_json(payload, out);
            }
            out.push('}');
            return;
        }
    };
    let _ = write!(out, "{{\"action\":\"{action}\",\"{field}\":");
    push_json_string(out, value);
    out.push('}');
}

fn write_hover(out: &mut String, hover: &HoverEvent) {
    match hover {
        HoverEvent::ShowText(text) => {
            out.push_str("{\"action\":\"show_text\",\"value\":");
            text.write_json(out);
            out.push('}');
        }
        HoverEvent::ShowItem {
            id,
            count,
            components,
        } => {
            out.push_str("{\"action\":\"show_item\",\"id\":");
            push_json_string(out, id);
            let _ = write!(out, ",\"count\":{count}");
            if !components.is_empty() {
                out.push_str(",\"components\":{");
                for (i, (name, snbt)) in components.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    push_json_string(out, name);
                    out.push(':');
                    super::snbt::to_json(snbt, out);
                }
                out.push('}');
            }
            out.push('}');
        }
        HoverEvent::ShowEntity { kind, uuid, name } => {
            out.push_str("{\"action\":\"show_entity\",\"id\":");
            push_json_string(out, kind);
            out.push_str(",\"uuid\":");
            write_uuid(out, *uuid);
            if let Some(name) = name {
                out.push_str(",\"name\":");
                name.write_json(out);
            }
            out.push('}');
        }
    }
}

impl From<&str> for Component {
    fn from(text: &str) -> Component {
        Component::text(text)
    }
}

impl From<String> for Component {
    fn from(text: String) -> Component {
        Component::text(text)
    }
}

impl From<Component> for Text {
    fn from(component: Component) -> Text {
        Text::json(component.to_json())
    }
}

impl From<&Component> for Text {
    fn from(component: &Component) -> Text {
        Text::json(component.to_json())
    }
}
