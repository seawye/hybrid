//! Legacy formatting codes (`&6Gold &lbold`, `§c`) as Adventure's `LegacyComponentSerializer`
//! reads them, with `&#rrggbb` and `&x&r&r&g&g&b&b` hex colours.

use super::component::{Component, Decoration, TextColor};
use crate::Color;

/// Deepest nesting of the components a run of codes builds; further codes start a new part,
/// so that hostile text cannot nest deeper than the server's stack allows.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoded {
    Mojang,
    KyoriHex,
    BungeeHex,
}

#[derive(Clone, Copy)]
enum Format {
    Color(TextColor),
    Decoration(Decoration),
    Reset,
}

fn mojang(c: char) -> Option<Format> {
    let c = c.to_ascii_lowercase();
    Some(match c {
        '0'..='9' | 'a'..='f' => {
            let i = c.to_digit(16)?;
            Format::Color(*TextColor::NAMED.get(usize::try_from(i).ok()?)?)
        }
        'k' => Format::Decoration(Decoration::Obfuscated),
        'l' => Format::Decoration(Decoration::Bold),
        'm' => Format::Decoration(Decoration::Strikethrough),
        'n' => Format::Decoration(Decoration::Underlined),
        'o' => Format::Decoration(Decoration::Italic),
        'r' => Format::Reset,
        _ => return None,
    })
}

fn hex(digits: &[char]) -> Option<TextColor> {
    let s: String = digits.iter().collect();
    let value = i32::from_str_radix(&s, 16).ok()?;
    Some(TextColor::rgb(Color::rgb(value.cast_unsigned())))
}

/// `decodeTextFormat`: the format of the code at `pos - 1`.
fn decode(chars: &[char], code: char, legacy: char, pos: usize) -> Option<(Encoded, Format)> {
    let kind =
        if pos >= 14 && chars.get(pos - 14) == Some(&code) && chars.get(pos - 13) == Some(&'x') {
            Encoded::BungeeHex
        } else if legacy == '#' && chars.len().saturating_sub(pos) >= 6 {
            Encoded::KyoriHex
        } else if mojang(legacy).is_some() {
            Encoded::Mojang
        } else {
            return None;
        };
    let format = match kind {
        Encoded::Mojang => mojang(legacy)?,
        Encoded::KyoriHex => Format::Color(hex(chars.get(pos..pos + 6)?)?),
        Encoded::BungeeHex => {
            let mut digits: Vec<char> = (0..6)
                .filter_map(|k| chars.get(pos - 1 - 2 * k).copied())
                .collect();
            digits.reverse();
            Format::Color(hex(&digits)?)
        }
    };
    Some((kind, format))
}

/// `applyFormat`: whether the format ends the run (a colour or reset).
fn apply(c: &mut Component, format: Format) -> bool {
    match format {
        Format::Reset => true,
        Format::Color(color) => {
            if c.style.color.is_none() {
                c.style.color = Some(color);
            }
            true
        }
        Format::Decoration(d) => {
            if let Some(slot) = c.style.decorations.get_mut(d.index()) {
                *slot = Some(true);
            }
            false
        }
    }
}

fn last_index_of(chars: &[char], c: char, from: isize) -> Option<usize> {
    let from = usize::try_from(from).ok()?;
    let end = from.min(chars.len().checked_sub(1)?);
    (0..=end).rev().find(|&i| chars.get(i) == Some(&c))
}

/// `LegacyComponentSerializer.deserialize` with `code` as the format character.
pub(crate) fn parse(input: &str, code: char) -> Component {
    let chars: Vec<char> = input.chars().collect();
    let len = isize::try_from(chars.len()).unwrap_or(isize::MAX);
    let Some(mut next) = last_index_of(&chars, code, len - 2) else {
        return Component::text(input);
    };
    let slice = |from: usize, to: usize| -> String {
        chars.get(from..to).unwrap_or_default().iter().collect()
    };
    let mut parts: Vec<Component> = Vec::new();
    let mut current: Option<(Component, usize)> = None;
    let mut reset = false;
    let mut pos = chars.len();
    loop {
        let legacy = chars.get(next + 1).copied().unwrap_or_default();
        if let Some((kind, format)) = decode(&chars, code, legacy, next + 2) {
            let from = next + if kind == Encoded::KyoriHex { 8 } else { 2 };
            if from < pos {
                let (mut c, depth) = match current.take() {
                    Some((c, depth)) if reset || depth >= MAX_DEPTH => {
                        parts.push(c);
                        reset = false;
                        (Component::empty(), 0)
                    }
                    Some((c, depth)) if c == Component::empty() => (c, depth),
                    Some((c, depth)) => (Component::empty().append(c), depth + 1),
                    None => (Component::empty(), 0),
                };
                c.content = super::component::Content::Text(slice(from, pos));
                current = Some((c, depth));
            } else if current.is_none() {
                current = Some((Component::empty(), 0));
            }
            if !reset && let Some((c, _)) = current.as_mut() {
                reset = apply(c, format);
            }
            if kind == Encoded::BungeeHex {
                next = next.saturating_sub(12);
            }
            pos = next;
        }
        let from = isize::try_from(next).unwrap_or(0) - 1;
        match last_index_of(&chars, code, from) {
            Some(n) => next = n,
            None => break,
        }
    }
    if let Some((c, _)) = current {
        parts.push(c);
    }
    let remaining = slice(0, pos);
    if parts.len() == 1 && remaining.is_empty() {
        return parts.pop().unwrap_or_default();
    }
    parts.reverse();
    // A builder's `append` skips empty components.
    parts.retain(|p| *p != Component::empty());
    Component::text(remaining).children(parts)
}
