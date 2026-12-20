//! `MiniMessage` markup as Adventure's default parser reads it (Paper's `MiniMessage.miniMessage()`:
//! not strict, standard tags, compacted): the same tokens, tree, tags and colour arithmetic, so
//! the same markup gives the same components.

use super::changer::{Changer, pride_colors};
use super::compact::compact;
use super::component::{
    ClickEvent, Component, Content, Decoration, Head, HoverEvent, NbtSource, Style, TextColor,
};

/// Deepest nesting of markup inside tag arguments (hover texts, translation arguments).
const MAX_NESTING: usize = 8;
/// Deepest nesting of open tags; tags further in style nothing below them, so that hostile
/// markup cannot nest the components deeper than the server's stack allows.
const MAX_DEPTH: usize = 64;

/// Parses markup; `None` when it holds legacy `§` codes, which Adventure refuses.
pub(crate) fn parse(markup: &str) -> Option<Component> {
    parse_nested(markup, 0)
}

fn parse_nested(markup: &str, nesting: usize) -> Option<Component> {
    let chars: Vec<char> = markup.chars().collect();
    let tokens = tokenize(&chars)?;
    let tree = Tree::build(&chars, &tokens, nesting);
    let root = tree.component(0);
    Some(compact(&root, None))
}

/// An argument read as markup, or as plain text once nested too deep.
fn nested(markup: &str, nesting: usize) -> Component {
    if nesting >= MAX_NESTING {
        return Component::text(markup);
    }
    parse_nested(markup, nesting + 1).unwrap_or_else(|| Component::text(markup))
}

// ---- tokens ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Open,
    Close,
    OpenClose,
}

#[derive(Clone, Debug)]
struct Token {
    start: usize,
    end: usize,
    kind: Kind,
    parts: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    Tag,
    Str,
}

fn is_legacy_code(c: char) -> bool {
    let c = c.to_ascii_lowercase();
    c.is_ascii_digit() || ('a'..='f').contains(&c) || c == 'r' || ('k'..='o').contains(&c)
}

/// `TokenParser.tokenize`: tags, closing tags and text between them; `None` on legacy codes.
fn tokenize(chars: &[char]) -> Option<Vec<Token>> {
    let mut tokens = first_pass(chars)?;
    for token in &mut tokens {
        if token.kind != Kind::Text {
            second_pass(chars, token);
        }
    }
    Some(tokens)
}

fn first_pass(chars: &[char]) -> Option<Vec<Token>> {
    let len = chars.len();
    let mut tokens = Vec::new();
    let accept = |tokens: &mut Vec<Token>, start: usize, end: usize, kind: Kind| {
        tokens.push(Token {
            start,
            end,
            kind,
            parts: Vec::new(),
        });
    };
    let mut state = State::Normal;
    let mut escaped = false;
    let mut token_end = 0usize;
    let mut marker = 0usize;
    let mut quote = '\0';
    let mut i = 0usize;
    while i < len {
        let c = chars.get(i).copied().unwrap_or_default();
        if c == '§' && chars.get(i + 1).is_some_and(|&n| is_legacy_code(n)) {
            return None;
        }
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < len {
            let next = chars.get(i + 1).copied().unwrap_or_default();
            match state {
                State::Normal => escaped = next == '<' || next == '\\',
                State::Tag => {
                    if next == '<' {
                        escaped = true;
                        state = State::Normal;
                    }
                }
                State::Str => escaped = next == quote || next == '\\',
            }
            if escaped {
                i += 1;
                continue;
            }
        }
        match state {
            State::Normal => {
                if c == '<' {
                    marker = i;
                    state = State::Tag;
                }
            }
            State::Tag => match c {
                '"' | '\'' => {
                    quote = c;
                    if chars.get(i + 1..).is_some_and(|rest| rest.contains(&c)) {
                        state = State::Str;
                    }
                }
                '<' => marker = i,
                '>' => {
                    if i == marker + 1 {
                        state = State::Normal;
                    } else {
                        if token_end != marker {
                            accept(&mut tokens, token_end, marker, Kind::Text);
                        }
                        token_end = i + 1;
                        let kind = if marker + 1 < len && chars.get(marker + 1) == Some(&'/') {
                            Kind::Close
                        } else if marker + 2 < len && chars.get(i - 1) == Some(&'/') {
                            Kind::OpenClose
                        } else {
                            Kind::Open
                        };
                        accept(&mut tokens, marker, token_end, kind);
                        state = State::Normal;
                    }
                }
                _ => {}
            },
            State::Str => {
                if c == quote {
                    state = State::Tag;
                }
            }
        }
        if i == len - 1 && state == State::Tag {
            // An unclosed tag is text: read on after its `<`.
            i = marker;
            state = State::Normal;
        }
        i += 1;
    }
    let last = tokens.last().map(|t| t.end);
    match last {
        None => accept(&mut tokens, 0, len, Kind::Text),
        Some(end) if end != len => accept(&mut tokens, end, len, Kind::Text),
        Some(_) => {}
    }
    Some(tokens)
}

/// Splits a tag into its parts at `:` (not in quotes, not before `//`).
fn second_pass(chars: &[char], token: &mut Token) {
    let start = if token.kind == Kind::Close {
        token.start + 2
    } else {
        token.start + 1
    };
    let end = if token.kind == Kind::OpenClose {
        token.end.saturating_sub(2)
    } else {
        token.end.saturating_sub(1)
    };
    let mut normal = true;
    let mut escaped = false;
    let mut quote = '\0';
    let mut marker = start;
    let mut i = start;
    while i < end {
        let c = chars.get(i).copied().unwrap_or_default();
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if c == '\\' && i + 1 < chars.len() {
            let next = chars.get(i + 1).copied().unwrap_or_default();
            escaped = if normal {
                next == '<' || next == '\\'
            } else {
                next == quote || next == '\\'
            };
            if escaped {
                i += 1;
                continue;
            }
        }
        if normal {
            if c == ':' {
                let url = i + 2 < chars.len()
                    && chars.get(i + 1) == Some(&'/')
                    && chars.get(i + 2) == Some(&'/');
                if !url {
                    if marker == i {
                        token.parts.push((i, i));
                        marker += 1;
                    } else {
                        token.parts.push((marker, i));
                        marker = i + 1;
                    }
                }
            } else if c == '\'' || c == '"' {
                normal = false;
                quote = c;
            }
        } else if c == quote {
            normal = true;
        }
        i += 1;
    }
    match token.parts.last() {
        Some(&(_, last)) => {
            if last != end {
                token.parts.push((last + 1, end.max(last + 1)));
            }
        }
        None => token.parts.push((start, end.max(start))),
    }
}

/// `TokenParser.unescape`: drops the `\` before each character `escapes` accepts.
fn unescape(chars: &[char], start: usize, end: usize, escapes: impl Fn(char) -> bool) -> String {
    let end = end.min(chars.len());
    let mut out = String::new();
    let mut i = start;
    while i < end {
        let c = chars.get(i).copied().unwrap_or_default();
        if c == '\\' && i + 1 < end && chars.get(i + 1).is_some_and(|&n| escapes(n)) {
            out.extend(chars.get(i + 1));
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// `TagPart.unquoteAndEscape`: a tag part without its quotes.
fn unquote(chars: &[char], start: usize, end: usize) -> String {
    if start >= end {
        return String::new();
    }
    let first = chars.get(start).copied().unwrap_or_default();
    let last = chars.get(end - 1).copied().unwrap_or_default();
    if first != '\'' && first != '"' {
        return chars.get(start..end).unwrap_or_default().iter().collect();
    }
    let inner_end = if last == '\'' || last == '"' {
        end - 1
    } else {
        end
    };
    if start + 1 > inner_end {
        return chars.get(start..end).unwrap_or_default().iter().collect();
    }
    unescape(chars, start + 1, inner_end, |c| c == first || c == '\\')
}

fn text_of(chars: &[char], token: &Token) -> String {
    unescape(chars, token.start, token.end, |c| c == '<' || c == '\\')
}

// ---- tree -----------------------------------------------------------------------------------

/// A resolved tag.
#[derive(Clone, Debug)]
pub(crate) enum Tag {
    /// Styles its children (`Tag.styling`: an empty text with the style).
    Styling(Style),
    /// Inserts a component; `children` whether tags inside it nest under it.
    Insert { value: Component, children: bool },
    /// Changes colours across its children (gradient, rainbow, pride).
    Changer(Changer),
    /// `<reset>`.
    Reset,
}

enum NodeKind {
    Root,
    Text(String),
    Tag(Box<Tag>),
}

struct Node {
    kind: NodeKind,
    parent: usize,
    children: Vec<usize>,
    parts: Vec<String>,
    /// The source range of a text node.
    range: (usize, usize),
}

struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    fn add(&mut self, parent: usize, kind: NodeKind, parts: Vec<String>) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            kind,
            parent,
            children: Vec::new(),
            parts,
            range: (0, 0),
        });
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(id);
        }
        id
    }

    /// A text node; one that directly follows a text node in the source joins it
    /// (`ElementNode.addChild`).
    fn add_text(&mut self, chars: &[char], parent: usize, token: &Token) {
        let last = self
            .nodes
            .get(parent)
            .and_then(|p| p.children.last().copied());
        if let Some(last) = last
            && let Some(prev) = self.nodes.get_mut(last)
            && matches!(prev.kind, NodeKind::Text(_))
            && prev.range.1 == token.start
        {
            let joined = Token {
                start: prev.range.0,
                end: token.end,
                kind: Kind::Text,
                parts: Vec::new(),
            };
            prev.kind = NodeKind::Text(text_of(chars, &joined));
            prev.range = (joined.start, joined.end);
            return;
        }
        let id = self.add(parent, NodeKind::Text(text_of(chars, token)), Vec::new());
        if let Some(n) = self.nodes.get_mut(id) {
            n.range = (token.start, token.end);
        }
    }

    /// `TokenParser.buildTree`, not strict.
    fn build(chars: &[char], tokens: &[Token], nesting: usize) -> Tree {
        let mut tree = Tree {
            nodes: vec![Node {
                kind: NodeKind::Root,
                parent: 0,
                children: Vec::new(),
                parts: Vec::new(),
                range: (0, 0),
            }],
        };
        let mut node = 0usize;
        for token in tokens {
            let as_text = |tree: &mut Tree, node: usize| tree.add_text(chars, node, token);
            match token.kind {
                Kind::Text => as_text(&mut tree, node),
                Kind::Open | Kind::OpenClose => {
                    let raw: String = token
                        .parts
                        .first()
                        .and_then(|&(s, e)| chars.get(s..e))
                        .unwrap_or_default()
                        .iter()
                        .collect();
                    let parts: Vec<String> = token
                        .parts
                        .iter()
                        .map(|&(s, e)| unquote(chars, s, e))
                        .collect();
                    let name = parts.first().map(|n| n.to_lowercase()).unwrap_or_default();
                    if !valid_tag_name(&raw.to_lowercase()) || !has(&name) {
                        as_text(&mut tree, node);
                        continue;
                    }
                    match resolve(&name, parts.get(1..).unwrap_or_default(), nesting) {
                        None => as_text(&mut tree, node),
                        Some(Tag::Reset) => node = 0,
                        Some(tag) => {
                            let nests = tree.depth(node) < MAX_DEPTH
                                && match &tag {
                                    Tag::Insert { children, .. } => *children,
                                    _ => true,
                                };
                            let id = tree.add(node, NodeKind::Tag(Box::new(tag)), parts);
                            if token.kind != Kind::OpenClose && nests {
                                node = id;
                            }
                        }
                    }
                }
                Kind::Close => {
                    let close: Vec<String> = token
                        .parts
                        .iter()
                        .map(|&(s, e)| unquote(chars, s, e))
                        .collect();
                    let name = close.first().map(|n| n.to_lowercase()).unwrap_or_default();
                    if !has(&name) {
                        as_text(&mut tree, node);
                        continue;
                    }
                    // Only `</reset>` as written resolves to the reset directive, which closes nothing.
                    if close.first().is_some_and(|n| n == "reset") {
                        continue;
                    }
                    match tree.closed_by(node, &close) {
                        Some(open) => node = tree.nodes.get(open).map_or(0, |n| n.parent),
                        None => as_text(&mut tree, node),
                    }
                }
            }
        }
        tree
    }

    fn depth(&self, mut node: usize) -> usize {
        let mut depth = 0;
        while node != 0 {
            depth += 1;
            node = self.nodes.get(node).map_or(0, |n| n.parent);
        }
        depth
    }

    /// The innermost open tag from `node` up that a closing tag closes.
    fn closed_by(&self, mut node: usize, close: &[String]) -> Option<usize> {
        while let Some(n) = self.nodes.get(node) {
            if !matches!(n.kind, NodeKind::Tag(_)) {
                return None;
            }
            let closes = close.len() <= n.parts.len()
                && close.first().map(|c| c.to_lowercase())
                    == n.parts.first().map(|o| o.to_lowercase())
                && close.iter().zip(&n.parts).skip(1).all(|(c, o)| c == o);
            if closes {
                return Some(node);
            }
            node = n.parent;
        }
        None
    }

    /// `MiniMessageParser.treeToComponent`.
    fn component(&self, id: usize) -> Component {
        let Some(node) = self.nodes.get(id) else {
            return Component::empty();
        };
        let mut changer = None;
        let tag = match &node.kind {
            NodeKind::Tag(tag) => Some(&**tag),
            _ => None,
        };
        let mut comp = match (&node.kind, tag) {
            (NodeKind::Text(text), _) => Component::text(text.clone()),
            (_, Some(Tag::Styling(style))) => {
                let mut c = Component::empty();
                c.style = style.clone();
                c
            }
            (_, Some(Tag::Insert { value, .. })) => value.clone(),
            (_, Some(Tag::Changer(c))) => {
                let mut c = c.clone();
                c.start(self.length(id));
                changer = Some(c);
                Component::empty()
            }
            _ => Component::empty(),
        };
        for &child in &node.children {
            // Children lists leave out the empty component.
            let child = self.component(child);
            if child != Component::empty() {
                comp.children.push(child);
            }
        }
        match changer {
            Some(mut c) => c.modify(&comp, 0),
            None => comp,
        }
    }

    /// The characters a colour changer spans (`AbstractColorChangingTag.visit`).
    fn length(&self, id: usize) -> usize {
        let Some(node) = self.nodes.get(id) else {
            return 0;
        };
        let own = match &node.kind {
            NodeKind::Text(text) => text.chars().count(),
            NodeKind::Tag(tag) => match &**tag {
                Tag::Insert { value, .. } => flat_length(value),
                _ => 0,
            },
            NodeKind::Root => 0,
        };
        own + node.children.iter().map(|&c| self.length(c)).sum::<usize>()
    }
}

/// The length of a component flattened with text as itself and anything else as one character.
fn flat_length(c: &Component) -> usize {
    let own = match &c.content {
        Content::Text(text) => text.chars().count(),
        _ => 1,
    };
    own + c.children.iter().map(flat_length).sum::<usize>()
}

/// `[!?#]?[a-z0-9_-]*`.
fn valid_tag_name(name: &str) -> bool {
    let body = name.strip_prefix(['!', '?', '#']).unwrap_or(name);
    body.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

// ---- tags -----------------------------------------------------------------------------------

const TAG_NAMES: [&str; 31] = [
    "hover",
    "click",
    "color",
    "colour",
    "c",
    "key",
    "lang",
    "translate",
    "tr",
    "lang_or",
    "translate_or",
    "tr_or",
    "insert",
    "font",
    "gradient",
    "rainbow",
    "reset",
    "newline",
    "br",
    "transition",
    "selector",
    "sel",
    "score",
    "nbt",
    "data",
    "pride",
    "shadow",
    "!shadow",
    "sprite",
    "head",
    "grey",
];

/// Whether a (lower-case) name is a standard tag.
fn has(name: &str) -> bool {
    TAG_NAMES.contains(&name)
        || name == "dark_grey"
        || TextColor::named(name).is_some()
        || hex_color(name).is_some()
        || decoration(name).is_some()
        || name.strip_prefix('!').and_then(decoration).is_some()
}

fn decoration(name: &str) -> Option<Decoration> {
    Some(match name {
        "obfuscated" | "obf" => Decoration::Obfuscated,
        "bold" | "b" => Decoration::Bold,
        "strikethrough" | "st" => Decoration::Strikethrough,
        "underlined" | "u" => Decoration::Underlined,
        "italic" | "i" | "em" => Decoration::Italic,
        _ => return None,
    })
}

/// `TextColor.fromHexString`: `#` and a hexadecimal `int` (sign allowed), low 24 bits.
fn hex_color(text: &str) -> Option<TextColor> {
    let digits = text.strip_prefix('#')?;
    let value = i32::from_str_radix(digits, 16).ok()?;
    Some(TextColor::rgb(crate::Color::rgb(value.cast_unsigned())))
}

/// `ColorTagResolver.resolveColorOrNull`.
pub(crate) fn color(name: &str) -> Option<TextColor> {
    match name {
        "" => None,
        "dark_grey" => Some(TextColor::DARK_GRAY),
        "grey" => Some(TextColor::GRAY),
        n if n.starts_with('#') => hex_color(n),
        n => TextColor::named(n),
    }
}

#[allow(clippy::unnecessary_wraps, reason = "the tail value of `resolve`")]
fn styling(f: impl FnOnce(&mut Style)) -> Option<Tag> {
    let mut style = Style::default();
    f(&mut style);
    Some(Tag::Styling(style))
}

#[allow(clippy::unnecessary_wraps, reason = "the tail value of `resolve`")]
fn insert(value: Component) -> Option<Tag> {
    Some(Tag::Insert {
        value,
        children: true,
    })
}

#[allow(clippy::unnecessary_wraps, reason = "the tail value of `resolve`")]
fn self_closing(value: Component) -> Option<Tag> {
    Some(Tag::Insert {
        value,
        children: false,
    })
}

/// Resolves a standard tag; `None` where Adventure fails to parse its arguments.
fn resolve(name: &str, args: &[String], nesting: usize) -> Option<Tag> {
    let arg = |i: usize| args.get(i).map(String::as_str);
    if let Some(d) = decoration(name) {
        let on = arg(0).is_none_or(|a| a != "false" && a != "off");
        return styling(|s| s.decorations[d.index()] = Some(on));
    }
    if let Some(d) = name.strip_prefix('!').and_then(decoration) {
        return styling(|s| s.decorations[d.index()] = Some(false));
    }
    match name {
        "color" | "colour" | "c" => {
            let c = color(&arg(0)?.to_lowercase())?;
            styling(|s| s.color = Some(c))
        }
        "hover" => hover(args, nesting).and_then(|h| styling(|s| s.hover = Some(h))),
        "click" => click(args),
        "key" => insert(Component::keybind(arg(0)?)),
        "lang" | "translate" | "tr" => {
            let with = args
                .get(1..)
                .unwrap_or_default()
                .iter()
                .map(|a| nested(a, nesting));
            insert(Component::translatable(arg(0)?).args(with))
        }
        "lang_or" | "translate_or" | "tr_or" => {
            let fallback = arg(1)?;
            let with = args
                .get(2..)
                .unwrap_or_default()
                .iter()
                .map(|a| nested(a, nesting));
            insert(
                Component::translatable(arg(0)?)
                    .fallback(fallback)
                    .args(with),
            )
        }
        "insert" => {
            let value = arg(0)?.to_owned();
            styling(|s| s.insertion = Some(value))
        }
        "font" => {
            let font = match (arg(0)?, arg(1)) {
                (key, None) => valid_key(key)?.to_owned(),
                (ns, Some(value)) => valid_key(&format!("{ns}:{value}"))?.to_owned(),
            };
            styling(|s| s.font = Some(font))
        }
        "gradient" => Changer::gradient(args).map(Tag::Changer),
        "rainbow" => Changer::rainbow(arg(0)).map(Tag::Changer),
        "pride" => pride(arg(0)),
        "transition" => transition(args),
        "reset" => Some(Tag::Reset),
        "newline" | "br" => self_closing(Component::newline()),
        "selector" | "sel" => {
            let mut c = Component::selector(arg(0)?);
            if let Some(separator) = arg(1) {
                c = c.separator(nested(separator, nesting));
            }
            insert(c)
        }
        "score" => insert(Component::score(arg(0)?, arg(1)?)),
        "nbt" | "data" => nbt(args, nesting),
        "shadow" => shadow(args),
        "!shadow" => styling(|s| s.shadow = Some(0)),
        "sprite" => {
            let (atlas, sprite) = match (arg(0)?, arg(1)) {
                (sprite, None) => (None, valid_key(sprite)?),
                (atlas, Some(sprite)) => (Some(valid_key(atlas)?), valid_key(sprite)?),
            };
            self_closing(Component::sprite(atlas, sprite))
        }
        "head" => head(args),
        named => {
            let c = color(named)?;
            styling(|s| s.color = Some(c))
        }
    }
}

/// `Key.key`: `[a-z0-9_.-]` namespace, `[a-z0-9_./-]` value.
fn valid_key(key: &str) -> Option<&str> {
    let (namespace, value) = key.split_once(':').unwrap_or(("", key));
    let ok_ns = namespace
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-'));
    let ok_value = value.chars().all(|c| {
        c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-' | '/')
    });
    (ok_ns && ok_value).then_some(key)
}

fn hover(args: &[String], nesting: usize) -> Option<HoverEvent> {
    let action = args.first()?;
    let rest = args.get(1..).unwrap_or_default();
    match action.as_str() {
        "show_text" => Some(HoverEvent::ShowText(Box::new(nested(
            rest.first()?,
            nesting,
        )))),
        "show_item" => {
            let id = valid_key(rest.first()?)?.to_owned();
            let count = match rest.get(1) {
                Some(c) => c.parse::<i32>().ok()?,
                None => 1,
            };
            let mut components = Vec::new();
            let data = rest.get(2..).unwrap_or_default();
            if !data.first().is_some_and(|d| d.starts_with('{')) {
                let mut pairs = data.iter();
                while let Some(key) = pairs.next() {
                    let value = pairs.next()?;
                    components.push((valid_key(key)?.to_owned(), value.clone()));
                }
            }
            Some(HoverEvent::ShowItem {
                id,
                count,
                components,
            })
        }
        "show_entity" => {
            let kind = valid_key(rest.first()?)?.to_owned();
            let uuid = java_uuid(rest.get(1)?)?;
            let name = rest.get(2).map(|n| Box::new(nested(n, nesting)));
            Some(HoverEvent::ShowEntity { kind, uuid, name })
        }
        _ => None,
    }
}

/// `UUID.fromString`: five `-`-separated hexadecimal groups.
fn java_uuid(text: &str) -> Option<u128> {
    if text.len() > 36 {
        return None;
    }
    let groups: Vec<&str> = text.split('-').collect();
    let [a, b, c, d, e] = groups.as_slice() else {
        return None;
    };
    let hex = |g: &str| {
        if g.is_empty() {
            None
        } else {
            u64::from_str_radix(g, 16).ok()
        }
    };
    let (a, b, c, d, e) = (hex(a)?, hex(b)?, hex(c)?, hex(d)?, hex(e)?);
    let hi = ((a & 0xFFFF_FFFF) << 32) | ((b & 0xFFFF) << 16) | (c & 0xFFFF);
    let lo = ((d & 0xFFFF) << 48) | (e & 0xFFFF_FFFF_FFFF);
    Some((u128::from(hi) << 64) | u128::from(lo))
}

fn click(args: &[String]) -> Option<Tag> {
    let action = args.first()?.to_lowercase();
    let value = || args.get(1).cloned();
    let event = match action.as_str() {
        "open_url" => ClickEvent::OpenUrl(value()?),
        "run_command" => ClickEvent::RunCommand(value()?),
        "suggest_command" => ClickEvent::SuggestCommand(value()?),
        "copy_to_clipboard" => ClickEvent::CopyToClipboard(value()?),
        "change_page" => ClickEvent::ChangePage(value()?.parse().ok()?),
        "custom" => ClickEvent::Custom {
            id: valid_key(&value()?)?.to_owned(),
            payload: args.get(2).cloned(),
        },
        // Opening files is not sent to clients by servers.
        "open_file" => {
            value()?;
            return styling(|_| {});
        }
        _ => return None,
    };
    styling(|s| s.click = Some(event))
}

fn pride(arg: Option<&str>) -> Option<Tag> {
    let mut phase = 0.0;
    let mut flag = "pride".to_owned();
    if let Some(value) = arg.map(str::to_lowercase) {
        if pride_colors(&value).is_some() {
            flag = value;
        } else if !value.is_empty() {
            phase = java_double(&value)?;
            if !(-1.0..=1.0).contains(&phase) {
                return None;
            }
        }
    }
    let colors = pride_colors(&flag)?;
    Some(Tag::Changer(Changer::gradient_of(colors, phase)))
}

/// `Double.parseDouble` for the forms markup uses.
pub(crate) fn java_double(text: &str) -> Option<f64> {
    let digits = text
        .trim()
        .strip_suffix(['d', 'D', 'f', 'F'])
        .unwrap_or(text.trim());
    if !digits.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    digits.parse::<f64>().ok().filter(|v| !v.is_nan())
}

fn transition(args: &[String]) -> Option<Tag> {
    let mut colors = Vec::new();
    let mut phase = 0.0f32;
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        if let Some(c) = color(arg) {
            colors.push(c);
            continue;
        }
        if iter.peek().is_some() {
            return None;
        }
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Adventure reads the phase as a float"
        )]
        let p = java_double(arg)? as f32;
        if !(-1.0..=1.0).contains(&p) {
            return None;
        }
        phase = p;
    }
    if !args.is_empty() && colors.len() < 2 {
        return None;
    }
    let negative = phase < 0.0;
    if negative {
        phase += 1.0;
        colors.reverse();
    }
    if colors.is_empty() {
        colors = vec![
            TextColor::rgb(crate::Color::rgb(0xFF_FFFF)),
            TextColor::rgb(crate::Color::rgb(0)),
        ];
    }
    let c = super::changer::transition_color(&colors, phase, negative);
    insert(Component::empty().color(c))
}

fn nbt(args: &[String], nesting: usize) -> Option<Tag> {
    let kind = args.first()?.to_lowercase();
    let id = args.get(1)?.clone();
    let source = match kind.as_str() {
        "block" => NbtSource::Block(id),
        "entity" => NbtSource::Entity(id),
        "storage" => NbtSource::Storage(valid_key(&id)?.to_owned()),
        _ => return None,
    };
    let mut c = Component::nbt(args.get(2)?.clone(), source);
    if let Some(next) = args.get(3) {
        if next == "interpret" {
            c = c.interpret(true);
        } else {
            c = c.separator(nested(next, nesting));
            if args.get(4).is_some_and(|i| i == "interpret") {
                c = c.interpret(true);
            }
        }
    }
    insert(c)
}

fn shadow(args: &[String]) -> Option<Tag> {
    let text = args.first()?.to_lowercase();
    let argb = if text.starts_with('#') && text.chars().count() == 9 {
        let digits = text.get(1..)?;
        let rgba = u32::from_str_radix(digits, 16).ok()?;
        rgba.rotate_right(8)
    } else {
        let c = color(&text)?;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Adventure reads the alpha as a float"
        )]
        let alpha = match args.get(1) {
            Some(a) => java_double(a)? as f32,
            None => 0.25,
        };
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Java's (int) cast of a float"
        )]
        let a = ((alpha * 255.0) as i32).to_le_bytes()[0];
        (u32::from(a) << 24) | c.color().value()
    };
    styling(|s| s.shadow = Some(argb))
}

fn head(args: &[String]) -> Option<Tag> {
    let tri = |a: &str| match a {
        "true" | "on" => Some(true),
        "false" | "off" => Some(false),
        _ => None,
    };
    let Some(first) = args.first() else {
        return self_closing(Component::head(Head::Viewer));
    };
    let hat = match args.get(1) {
        None => {
            if let Some(hat) = tri(first) {
                return self_closing(Component::head(Head::Viewer).hat(hat));
            }
            true
        }
        Some(second) => tri(second).unwrap_or(true),
    };
    if args.len() > 2 {
        return None;
    }
    let head = if let Some(id) = java_uuid(first) {
        Head::Id(id)
    } else if first.contains('/') && valid_key(first).is_some() {
        Head::Texture(first.clone())
    } else {
        let name = first.trim();
        let valid = name.chars().count() <= 16 && name.chars().all(|c| c > ' ' && c < '\u{7f}');
        if !valid {
            return None;
        }
        Head::Name(name.to_owned())
    };
    self_closing(Component::head(head).hat(hat))
}
