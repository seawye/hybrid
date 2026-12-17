//! The plugin's chat lines as JSON text components, in the colours of the server's own
//! answers: translation keys `hybrid.command.trim.<key>` with an English fallback.

use serde_json::{Value, json};

/// Grey: plain text.
pub(crate) const TEXT: &str = "gray";
/// White: values.
const VALUE: &str = "white";
/// Yellow: names.
const NAME: &str = "yellow";
/// Gold: titles and warnings.
const TITLE: &str = "gold";
/// Dark grey: decoration.
const DECOR: &str = "dark_gray";
/// Green: success.
const SUCCESS: &str = "green";
/// Red: errors.
const ERROR: &str = "red";
/// Gold: warnings.
pub(crate) const WARNING: &str = "gold";

/// A text component.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line(Value);

impl Line {
    /// Plain text.
    pub(crate) fn text(text: impl Into<String>) -> Line {
        Line(json!({ "text": text.into() }))
    }

    /// Text in a colour.
    pub(crate) fn colored(text: impl Into<String>, color: &str) -> Line {
        Line(json!({ "text": text.into(), "color": color }))
    }

    /// Appends `other`.
    #[must_use]
    pub(crate) fn append(mut self, other: Line) -> Line {
        let extra = self.0.as_object_mut().and_then(|o| {
            o.entry("extra")
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
        });
        if let Some(extra) = extra {
            extra.push(other.0);
        }
        self
    }

    fn with(mut self, key: &str, value: Value) -> Line {
        if let Some(o) = self.0.as_object_mut() {
            o.entry(key).or_insert(value);
        }
        self
    }

    /// Shows `text` on hover.
    #[must_use]
    pub(crate) fn hover(self, text: Line) -> Line {
        let Line(text) = text;
        self.with(
            "hover_event",
            json!({ "action": "show_text", "value": text }),
        )
    }

    /// Runs `command` on a click.
    #[must_use]
    pub(crate) fn click_run(self, command: &str) -> Line {
        self.with(
            "click_event",
            json!({ "action": "run_command", "command": command }),
        )
    }

    /// The JSON of the component.
    pub(crate) fn json(&self) -> String {
        self.0.to_string()
    }

    /// The text for the console: translations by their fallback, hover and clicks left out.
    pub(crate) fn plain(&self) -> String {
        let mut out = String::new();
        plain(&self.0, &mut out);
        out
    }
}

fn plain(v: &Value, out: &mut String) {
    if let Some(text) = v.get("text").and_then(Value::as_str) {
        out.push_str(text);
    }
    if let Some(fallback) = v.get("fallback").and_then(Value::as_str) {
        let args: Vec<String> = v
            .get("with")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|arg| {
                        let mut s = String::new();
                        plain(arg, &mut s);
                        s
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut args = args.into_iter();
        let mut rest = fallback;
        while let Some(i) = rest.find("%s") {
            out.push_str(&rest[..i]);
            out.push_str(&args.next().unwrap_or_default());
            rest = &rest[i + 2..];
        }
        out.push_str(rest);
    }
    for extra in v
        .get("extra")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        plain(extra, out);
    }
}

/// A text of the trim commands: key `hybrid.command.trim.<key>`, English fallback, its
/// `%s` filled with `args`.
pub(crate) fn t(key: &str, fallback: &str, args: Vec<Line>) -> Line {
    let with: Vec<Value> = args.into_iter().map(|a| a.0).collect();
    let mut v = json!({
        "translate": format!("hybrid.command.trim.{key}"),
        "fallback": fallback,
    });
    if !with.is_empty() {
        v["with"] = Value::Array(with);
    }
    Line(v)
}

fn paint(line: Line, color: &str) -> Line {
    line.with("color", Value::String(color.to_owned()))
}

/// A value: white.
pub(crate) fn value(text: impl Into<String>) -> Line {
    Line::colored(text, VALUE)
}

/// A name: yellow.
pub(crate) fn name(text: impl Into<String>) -> Line {
    Line::colored(text, NAME)
}

/// Grey text.
pub(crate) fn text(line: Line) -> Line {
    paint(line, TEXT)
}

/// Green: done.
pub(crate) fn success(line: Line) -> Line {
    paint(line, SUCCESS)
}

/// Red: failed.
pub(crate) fn error(line: Line) -> Line {
    paint(line, ERROR)
}

/// Gold: a warning.
pub(crate) fn warning(line: Line) -> Line {
    paint(line, WARNING)
}

/// `--- Title ---`.
pub(crate) fn header(title: Line) -> Line {
    Line::colored("--- ", DECOR)
        .append(paint(title, TITLE))
        .append(Line::colored(" ---", DECOR))
}

/// `Label: value`, the label grey.
pub(crate) fn field(label: Line, value: Line) -> Line {
    Line::colored("", TEXT)
        .append(label)
        .append(Line::text(": "))
        .append(value)
}

/// An entry of a list: ` • ` and the entry.
pub(crate) fn item(entry: Line) -> Line {
    Line::colored(" • ", DECOR).append(entry)
}

/// A click that runs `command`, with `what` it does on hover.
pub(crate) fn run(line: Line, command: &str, what: Line) -> Line {
    line.click_run(command).hover(what)
}

/// `[label]` in green that runs `command`, the command on hover.
pub(crate) fn button(label: Line, command: &str) -> Line {
    Line::colored("[", SUCCESS)
        .append(label)
        .append(Line::text("]"))
        .click_run(command)
        .hover(Line::text(command))
}

/// A whole number with thousands separators: `1,234,567`.
pub(crate) fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() * 2);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Bytes as `12.3 MiB`.
pub(crate) fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    #[allow(clippy::cast_precision_loss, reason = "an approximate size")]
    let mut v = n as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit + 1 < UNITS.len() {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

/// An area of `chunks` in km² or m².
pub(crate) fn area(chunks: u64) -> String {
    let m2 = chunks.saturating_mul(256);
    if m2 >= 1_000_000 {
        #[allow(clippy::cast_precision_loss, reason = "an approximate area")]
        let km2 = m2 as f64 / 1e6;
        format!("{km2:.2} km²")
    } else {
        format!("{} m²", number(m2))
    }
}
