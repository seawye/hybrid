//! Rendering components to strings (`Component.getString`) and to legacy `§` codes.
//!
//! Translatable arguments can be repeated in a template (`%1$s%1$s`), so nested translatables
//! would grow the output exponentially with their depth. A render therefore stops at
//! [`MAX_RENDER_BYTES`] of output and after [`MAX_RENDER_STEPS`] visited components (every
//! argument expansion counts), the way the Vanilla client caps text it lays out; ordinary text
//! stays far below both.

use super::{Arg, Color, Component, Content, Style, java_double, java_float};

/// Most bytes one render writes; the output is cut at a character boundary there.
pub const MAX_RENDER_BYTES: usize = 32 * 1024;
/// Most components one render visits, each expansion of a template argument included: an
/// expansion with an empty result costs time without growing the output.
pub const MAX_RENDER_STEPS: usize = 1 << 16;

/// The state of one render: the language table and the steps left.
struct Render<'a> {
    language: &'a dyn Fn(&str) -> Option<String>,
    steps: usize,
}

impl Render<'_> {
    /// Takes one step; `false` once the steps or the output budget are used up.
    fn step(&mut self, out: &str) -> bool {
        if self.steps == 0 || out.len() >= MAX_RENDER_BYTES {
            return false;
        }
        self.steps = self.steps.saturating_sub(1);
        true
    }

    /// The template of a translatable part: the language's, else the fallback, else the key.
    fn template(&self, key: &str, fallback: Option<&str>) -> String {
        (self.language)(key)
            .or_else(|| fallback.map(str::to_owned))
            .unwrap_or_else(|| key.to_owned())
    }
}

/// Cuts a finished render to [`MAX_RENDER_BYTES`].
fn finish(mut out: String) -> String {
    if out.len() > MAX_RENDER_BYTES {
        out.truncate(out.floor_char_boundary(MAX_RENDER_BYTES));
    }
    out
}

/// A translation argument that is not a component, as `getString` shows it.
fn push_scalar_arg(arg: &Arg, out: &mut String) {
    match arg {
        Arg::Component(_) => {}
        Arg::String(v) => out.push_str(v),
        Arg::Byte(v) => out.push_str(&v.to_string()),
        Arg::Short(v) => out.push_str(&v.to_string()),
        Arg::Int(v) => out.push_str(&v.to_string()),
        Arg::Long(v) => out.push_str(&v.to_string()),
        Arg::Float(v) => out.push_str(&java_float(*v)),
        Arg::Double(v) => out.push_str(&java_double(*v)),
        Arg::Bool(v) => out.push_str(&v.to_string()),
    }
}

/// The resolved colour and formats of a part, for [`Component::to_legacy_in`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one flag per legacy format code, compared as a whole"
)]
struct Legacy {
    color: Option<Color>,
    bold: bool,
    italic: bool,
    underlined: bool,
    strikethrough: bool,
    obfuscated: bool,
}

impl Legacy {
    /// The style of a child: what it sets, else the parent's.
    fn inherit(self, style: &Style) -> Self {
        Self {
            color: style.color.or(self.color),
            bold: style.bold.unwrap_or(self.bold),
            italic: style.italic.unwrap_or(self.italic),
            underlined: style.underlined.unwrap_or(self.underlined),
            strikethrough: style.strikethrough.unwrap_or(self.strikethrough),
            obfuscated: style.obfuscated.unwrap_or(self.obfuscated),
        }
    }

    /// Writes the codes that switch from `last` to this style (nothing if it is the same).
    fn switch(self, last: &mut Legacy, out: &mut String) {
        if *last == self {
            return;
        }
        *last = self;
        out.push_str("§r");
        match self.color {
            Some(Color::Named(named)) => {
                out.push('§');
                out.push(named.legacy_code());
            }
            Some(Color::Rgb(rgb)) => {
                out.push_str("§x");
                for digit in format!("{:06x}", rgb & 0xff_ffff).chars() {
                    out.push('§');
                    out.push(digit);
                }
            }
            None => {}
        }
        for (on, code) in [
            (self.obfuscated, "§k"),
            (self.bold, "§l"),
            (self.strikethrough, "§m"),
            (self.underlined, "§n"),
            (self.italic, "§o"),
        ] {
            if on {
                out.push_str(code);
            }
        }
    }
}

/// What filling in one template argument did.
enum Filled {
    Done,
    /// No argument of that index (`TranslatableFormatException`).
    Missing,
    /// The render budget is used up: the template stops here.
    Exhausted,
}

/// Fills `%s`, `%<n>$s` and `%%` of a translation template (`decomposeTemplate`) into `out`;
/// `false` on another conversion or a missing argument. Stops early once `out` reaches
/// [`MAX_RENDER_BYTES`] or `arg` runs out of budget.
fn fill_template(
    format: &str,
    out: &mut String,
    mut arg: impl FnMut(usize, &mut String) -> Filled,
) -> bool {
    let mut next = 0usize;
    let mut rest = format;
    while let Some(at) = rest.find('%') {
        if out.len() >= MAX_RENDER_BYTES {
            return true;
        }
        out.push_str(rest.get(..at).unwrap_or_default());
        let spec = rest.get(at.saturating_add(1)..).unwrap_or_default();
        let digits = spec.bytes().take_while(u8::is_ascii_digit).count();
        let (index, after) = match spec.get(digits..).and_then(|s| s.strip_prefix('$')) {
            Some(after) if digits > 0 => (
                spec.get(..digits)
                    .and_then(|d| d.parse::<usize>().ok())
                    .and_then(|n| n.checked_sub(1)),
                after,
            ),
            _ => (None, spec),
        };
        let mut chars = after.chars();
        match chars.next() {
            Some('%') if digits == 0 => out.push('%'),
            Some('s') => {
                let i = match index {
                    Some(i) => i,
                    None if digits > 0 => return false,
                    None => {
                        let i = next;
                        next = next.saturating_add(1);
                        i
                    }
                };
                match arg(i, out) {
                    Filled::Done => {}
                    Filled::Missing => return false,
                    Filled::Exhausted => return true,
                }
            }
            Some(_) | None => return false,
        }
        rest = chars.as_str();
    }
    if out.len() < MAX_RENDER_BYTES {
        out.push_str(rest);
    }
    true
}

impl Component {
    /// `Component.getString` with a language table (Vanilla's server uses `en_us`):
    /// translatable parts are filled in like `TranslatableContents.decomposeTemplate`; a
    /// missing key shows the fallback or the key. At most [`MAX_RENDER_BYTES`] long.
    pub fn to_string_in(&self, language: &dyn Fn(&str) -> Option<String>) -> String {
        let mut render = Render {
            language,
            steps: MAX_RENDER_STEPS,
        };
        let mut out = String::new();
        self.collect_string(&mut render, &mut out, 0);
        finish(out)
    }

    /// [`Self::to_string_in`] with the colours and formats as legacy `§` codes (`§c`, `§l`, hex
    /// colours as `§x§r§r§g§g§b§b`), for a console that shows them: never sent to clients.
    pub fn to_legacy_in(&self, language: &dyn Fn(&str) -> Option<String>) -> String {
        let mut render = Render {
            language,
            steps: MAX_RENDER_STEPS,
        };
        let mut out = String::new();
        let mut last = Legacy::default();
        self.collect_legacy(&mut render, &mut out, 0, Legacy::default(), &mut last);
        finish(out)
    }

    fn collect_legacy(
        &self,
        render: &mut Render<'_>,
        out: &mut String,
        depth: usize,
        parent: Legacy,
        last: &mut Legacy,
    ) {
        if depth > 64 || !render.step(out) {
            return;
        }
        let depth = depth.saturating_add(1);
        let own = parent.inherit(&self.style);
        match &self.content {
            Content::Translatable {
                key,
                fallback,
                args,
            } => {
                let format = render.template(key, fallback.as_deref());
                own.switch(last, out);
                let start = out.len();
                let arg = |i: usize, out: &mut String| -> Filled {
                    match args.get(i) {
                        Some(Arg::Component(c)) => {
                            c.collect_legacy(render, out, depth, own, last);
                            own.switch(last, out);
                        }
                        // A scalar costs a step too, also one that adds nothing.
                        Some(arg) if render.step(out) => push_scalar_arg(arg, out),
                        Some(_) => return Filled::Exhausted,
                        None => return Filled::Missing,
                    }
                    Filled::Done
                };
                if !fill_template(&format, out, arg) {
                    out.truncate(start);
                    out.push_str(&format);
                }
            }
            Content::Text(t) | Content::Keybind(t) | Content::Selector { pattern: t, .. } => {
                if !t.is_empty() {
                    own.switch(last, out);
                    out.push_str(t);
                }
            }
            Content::Score { .. } | Content::Nbt { .. } | Content::Object { .. } => {}
        }
        for e in &self.extra {
            e.collect_legacy(render, out, depth, own, last);
        }
    }

    fn collect_string(&self, render: &mut Render<'_>, out: &mut String, depth: usize) {
        // Arguments nest; a malicious depth is cut like elsewhere (SEC-04).
        if depth > 64 || !render.step(out) {
            return;
        }
        let depth = depth.saturating_add(1);
        match &self.content {
            Content::Translatable {
                key,
                fallback,
                args,
            } => {
                let format = render.template(key, fallback.as_deref());
                let start = out.len();
                let arg = |i: usize, out: &mut String| -> Filled {
                    match args.get(i) {
                        Some(Arg::Component(c)) => c.collect_string(render, out, depth),
                        // A scalar costs a step too, also one that adds nothing.
                        Some(arg) if render.step(out) => push_scalar_arg(arg, out),
                        Some(_) => return Filled::Exhausted,
                        None => return Filled::Missing,
                    }
                    Filled::Done
                };
                if !fill_template(&format, out, arg) {
                    // `TranslatableFormatException`: the raw template.
                    out.truncate(start);
                    out.push_str(&format);
                }
            }
            Content::Text(t) => out.push_str(t),
            Content::Keybind(k) => out.push_str(k),
            Content::Selector { pattern, .. } => out.push_str(pattern),
            Content::Score { .. } | Content::Nbt { .. } | Content::Object { .. } => {}
        }
        for e in &self.extra {
            e.collect_string(render, out, depth);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::MAX_RENDER_BYTES;
    use crate::text::Component;

    /// `depth` translatables nested in each other, each repeating its argument `copies` times.
    fn bomb(depth: usize, copies: usize, leaf: &str) -> Component {
        let mut c = Component::text(leaf);
        for _ in 0..depth {
            c = Component::translatable("x.unknown", vec![c]).fallback("%1$s".repeat(copies));
        }
        c
    }

    #[test]
    fn repeated_arguments_stop_at_the_output_budget() {
        let c = bomb(40, 2, "ab");
        assert_eq!(c.to_string_in(&|_| None).len(), MAX_RENDER_BYTES);
        let legacy = c
            .color(crate::text::Color::Rgb(0x12_3456))
            .to_legacy_in(&|_| None);
        assert!(legacy.len() <= MAX_RENDER_BYTES);
    }

    #[test]
    fn empty_expansions_stop_at_the_step_budget() {
        // 2^40 expansions without output: finishes only because the steps run out.
        assert_eq!(bomb(40, 2, "").to_string_in(&|_| None), "");
        assert_eq!(bomb(40, 2, "").to_legacy_in(&|_| None), "");
    }

    #[test]
    fn empty_scalar_placeholders_count_against_the_step_budget() {
        // Each level repeats a component argument twice and an empty string 20000 times.
        let mut c = Component::text("");
        let template = format!("%1$s%1$s{}", "%2$s".repeat(20_000));
        for _ in 0..40 {
            let args = vec![
                crate::text::Arg::from(c),
                crate::text::Arg::String(String::new()),
            ];
            c = Component::translatable_args("x.unknown", args).fallback(template.clone());
        }
        let started = hybrid_platform::time::now();
        assert_eq!(c.to_string_in(&|_| None), "");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn the_cut_keeps_whole_characters() {
        let s = bomb(30, 2, "é").to_string_in(&|_| None);
        assert!(s.len() <= MAX_RENDER_BYTES && s.chars().all(|c| c == 'é'));
    }

    #[test]
    fn ordinary_text_is_unchanged() {
        let c = Component::translatable(
            "death.attack.player",
            vec![Component::text("Alex"), Component::text("Steve")],
        )
        .append(Component::text("!"));
        let lang = |k: &str| (k == "death.attack.player").then(|| "%s was slain by %s".to_owned());
        assert_eq!(c.to_string_in(&lang), "Alex was slain by Steve!");
        let broken = Component::translatable("k", vec![Component::text("a")]).fallback("%2$s x");
        assert_eq!(broken.to_string_in(&|_| None), "%2$s x");
        assert_eq!(bomb(5, 2, "a").to_string_in(&|_| None), "a".repeat(32));
    }
}

#[cfg(test)]
mod string_tests {
    use super::super::{Arg, Component};

    #[test]
    fn fills_templates_like_vanilla() {
        let lang = |key: &str| match key {
            "commands.list.players" => {
                Some("There are %s of a max of %s players online: %s".to_owned())
            }
            "swap" => Some("%2$s then %1$s, 100%%".to_owned()),
            "bad" => Some("%d".to_owned()),
            _ => None,
        };
        let list = Component::translatable_args(
            "commands.list.players",
            vec![Arg::Int(0), Arg::Int(20), Arg::String(String::new())],
        );
        assert_eq!(
            list.to_string_in(&lang),
            "There are 0 of a max of 20 players online: "
        );
        let swap = Component::translatable_args(
            "swap",
            vec![Arg::String("a".into()), Arg::String("b".into())],
        );
        assert_eq!(swap.to_string_in(&lang), "b then a, 100%");
        assert_eq!(
            Component::translatable("bad", vec![]).to_string_in(&lang),
            "%d"
        );
        assert_eq!(
            Component::translatable("missing", vec![]).to_string_in(&lang),
            "missing"
        );
    }
}
