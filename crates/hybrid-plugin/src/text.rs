//! Texts for players: plain, JSON text components, components built in code ([`Component`]),
//! `MiniMessage` markup ([`Text::mini`]) or legacy codes ([`Text::legacy`]).

use std::fmt::Write as _;

use hybrid_abi::{self as abi, text_format};

mod changer;
mod compact;
mod component;
mod legacy;
mod mini;
mod snbt;

pub use component::{ClickEvent, Component, Decoration, Head, HoverEvent, NbtSource, TextColor};

/// A text for players (chat, titles, names, kick reasons).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Text {
    text: String,
    json: bool,
}

impl Text {
    /// Plain text.
    pub fn plain(text: impl Into<String>) -> Text {
        Text {
            text: text.into(),
            json: false,
        }
    }

    /// A JSON text component, e.g. `{"text":"Hi","color":"gold"}`.
    pub fn json(component: impl Into<String>) -> Text {
        Text {
            text: component.into(),
            json: true,
        }
    }

    /// `MiniMessage` markup, read as Paper's `MiniMessage.miniMessage().deserialize` reads it:
    /// colours (`<gold>`, `<#ff8800>`, `<color:red>`), decorations (`<bold>`, `<!italic>`),
    /// `<click:run_command:/spawn>`, `<hover:show_text:'<red>Hi'>`, `<insert:text>`,
    /// `<font:uniform>`, `<gradient:red:blue>`, `<rainbow>`, `<transition>`, `<pride>`,
    /// `<shadow>`, `<lang:key:args..>`, `<lang_or:key:fallback>`, `<key:key.jump>`,
    /// `<newline>`, `<selector>`, `<score>`, `<nbt>`, `<sprite>`, `<head>` and `<reset>`.
    /// Unknown tags and tags with bad arguments stay as text; `\<` is a literal `<`. Markup
    /// with legacy `§` codes, which Adventure refuses, is shown as plain text.
    pub fn mini(markup: &str) -> Text {
        match mini::parse(markup) {
            Some(component) => Text::from(component),
            None => Text::plain(markup),
        }
    }

    /// Text with `&` codes, as Adventure's `legacyAmpersand()` reads it: `&6` gold, `&l` bold,
    /// `&r` reset, `&#ff8800` and `&x&f&f&8&8&0&0` hex colours.
    pub fn legacy(text: &str) -> Text {
        Text::from(legacy::parse(text, '&'))
    }

    /// Text with `§` codes (`legacySection()`), as old plugins and some clients write it.
    pub fn legacy_section(text: &str) -> Text {
        Text::from(legacy::parse(text, '§'))
    }

    /// The text as given.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether it is a JSON text component.
    pub fn is_json(&self) -> bool {
        self.json
    }

    /// The words without formatting, for the console and logs: a JSON component's `text`
    /// values joined (translated and other components contribute nothing).
    pub(crate) fn plain_text(&self) -> String {
        if !self.json {
            return self.text.clone();
        }
        let mut out = String::new();
        let mut rest = self.text.as_str();
        while let Some(i) = rest.find("\"text\":\"") {
            rest = &rest[i + 8..];
            let mut chars = rest.char_indices();
            while let Some((at, c)) = chars.next() {
                match c {
                    '"' => {
                        rest = &rest[at + 1..];
                        break;
                    }
                    '\\' => match chars.next().map(|(_, e)| e) {
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some('u') => {
                            let hex: String = chars.by_ref().take(4).map(|(_, h)| h).collect();
                            out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                        }
                        Some(e) => out.push(e),
                        None => {}
                    },
                    c => out.push(c),
                }
            }
        }
        out
    }

    /// The text as the ABI passes it, borrowed from `self`.
    pub fn raw(&self) -> abi::Text {
        abi::Text {
            text: abi::Str::new(&self.text),
            format: if self.json {
                text_format::JSON
            } else {
                text_format::PLAIN
            },
        }
    }
}

type ClickFn = Box<dyn Fn(&crate::Ctx<'_>, abi::Uuid, &str) -> crate::Result<()> + Send + Sync>;

/// Registers a click callback (Paper's `ClickEvent.callback`, needs players 1.22) and returns
/// the id of its custom click action: a text whose click event is
/// `{"action":"custom","id":<the id>}` runs `f` with the player and the click's payload (SNBT,
/// empty without one) on the player's owner, with a read-only view of its world. It runs at
/// most `uses` times (0: any number), ends after `ttl_seconds` (0: never), and only for
/// `player` when one is given.
///
/// ```no_run
/// # use hybrid_plugin::prelude::*;
/// # fn f(player: Uuid) -> Result<()> {
/// let id = hybrid_plugin::click_callback(1, 300, Some(player), |_ctx, _who, _payload| {
///     // the player confirmed
///     Ok(())
/// })?;
/// let text = Text::json(format!(
///     r#"{{"text":"[Confirm]","click_event":{{"action":"custom","id":"{id}"}}}}"#
/// ));
/// # Ok(()) }
/// ```
pub fn click_callback(
    uses: u32,
    ttl_seconds: u32,
    player: Option<abi::Uuid>,
    f: impl Fn(&crate::Ctx<'_>, abi::Uuid, &str) -> crate::Result<()> + Send + Sync + 'static,
) -> crate::Result<String> {
    let f: ClickFn = Box::new(f);
    let user = crate::entry::Handover::new(f);
    let spec = abi::players::ClickCallbackSpec {
        size: abi::size_of::<abi::players::ClickCallbackSpec>(),
        run: run_click,
        drop: Some(crate::entry::drop_box::<ClickFn>),
        user: user.user(),
        uses,
        ttl_seconds,
        player: player.unwrap_or(abi::Uuid::from_u128(0)),
    };
    let id = user.settle(crate::raw::players::click_callback(&spec))?;
    Ok(format!("hybrid:callback/{id}"))
}

unsafe extern "C" fn run_click(
    user: *mut std::ffi::c_void,
    ctx: abi::Ctx,
    player: abi::Uuid,
    payload: abi::Str,
) -> abi::Status {
    crate::entry::guard(|| {
        // SAFETY: `user` is the callback's box, alive until the host drops it; the payload is
        // valid for the call.
        let (Some(f), payload) = (unsafe { (user.cast::<ClickFn>().as_ref(), str(payload)) })
        else {
            return abi::status::INVALID_ARGUMENT;
        };
        let ctx = crate::Ctx::new(ctx);
        crate::entry::report("a click callback", Some(f(&ctx, player, payload)))
    })
}

impl From<&str> for Text {
    fn from(text: &str) -> Text {
        Text::plain(text)
    }
}

impl From<String> for Text {
    fn from(text: String) -> Text {
        Text::plain(text)
    }
}

impl From<&String> for Text {
    fn from(text: &String) -> Text {
        Text::plain(text.clone())
    }
}

/// [`Text::mini`] with `format!` arguments: `text!("<gold>Welcome, {}!", name)`. The arguments
/// are read as markup too; pass untrusted text through [`Text::plain`] instead.
#[macro_export]
macro_rules! text {
    ($($arg:tt)*) => { $crate::Text::mini(&format!($($arg)*)) };
}

/// A borrowed ABI string as `&str`; invalid UTF-8 becomes empty.
///
/// # Safety
///
/// `s` points to `s.len` readable bytes that outlive `'a`.
pub(crate) unsafe fn str<'a>(s: abi::Str) -> &'a str {
    // SAFETY: guaranteed by the caller.
    unsafe { s.to_str() }.unwrap_or_default()
}

pub(crate) fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_reads_as_adventure_reads_it() {
        assert_eq!(
            Text::mini("<gold>Hi <b>there</b></gold>!").as_str(),
            r#"{"text":"","extra":[{"text":"Hi ","color":"gold","extra":[{"text":"there","bold":true}]},{"text":"!"}]}"#
        );
        assert_eq!(
            Text::mini("a \\<b> <nope>").as_str(),
            r#"{"text":"a <b> <nope>"}"#
        );
        // Adventure 5.2's colours for each letter.
        assert_eq!(
            Text::mini("<gradient:red:blue>abc</gradient>").as_str(),
            r##"{"text":"","extra":[{"text":"a","color":"red"},{"text":"b","color":"#AA55AA"},{"text":"c","color":"blue"}]}"##
        );
        assert_eq!(
            Text::mini("<rainbow>ab</rainbow>").as_str(),
            r##"{"text":"","extra":[{"text":"a","color":"#FF0000"},{"text":"b","color":"#00FFFF"}]}"##
        );
        assert_eq!(Text::mini("§cno").as_str(), "§cno");
        assert_eq!(
            Text::legacy("&6Gold &lbold&r plain").as_str(),
            r#"{"text":"","extra":[{"text":"Gold ","color":"gold","extra":[{"text":"bold","bold":true}]},{"text":" plain"}]}"#
        );
    }

    #[test]
    fn console_shows_the_words_only() {
        assert_eq!(
            Text::mini("<gold>Hi <b>\"x\"</b></gold>!").plain_text(),
            "Hi \"x\"!"
        );
        assert_eq!(Text::plain("<b>").plain_text(), "<b>");
    }
}
