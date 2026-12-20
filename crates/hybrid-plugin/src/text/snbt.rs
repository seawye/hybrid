//! SNBT values written as JSON, for the parts of a JSON text that hold NBT (item components of
//! `show_item`, the payload of a custom click): JSON's numbers lose their SNBT type suffix as
//! in Vanilla's `JsonOps`.

use super::push_json_string;

/// Deepest nesting read, as NBT allows.
const MAX_DEPTH: usize = 512;

/// Writes `snbt` as JSON; what does not read as SNBT is written as a JSON string.
pub(crate) fn to_json(snbt: &str, out: &mut String) {
    let chars: Vec<char> = snbt.chars().collect();
    let mut reader = Reader {
        chars: &chars,
        at: 0,
    };
    let mut json = String::new();
    let ok = reader.value(&mut json, 0).is_some() && {
        reader.skip_space();
        reader.at == chars.len()
    };
    if ok {
        out.push_str(&json);
    } else {
        push_json_string(out, snbt);
    }
}

struct Reader<'a> {
    chars: &'a [char],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.skip_space();
        if self.peek() == Some(c) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn value(&mut self, out: &mut String, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_space();
        match self.peek()? {
            '{' => self.compound(out, depth),
            '[' => self.list(out, depth),
            '"' | '\'' => {
                let s = self.quoted()?;
                push_json_string(out, &s);
                Some(())
            }
            _ => {
                let word = self.word();
                if word.is_empty() {
                    return None;
                }
                out.push_str(&scalar(&word));
                Some(())
            }
        }
    }

    fn compound(&mut self, out: &mut String, depth: usize) -> Option<()> {
        self.at += 1;
        out.push('{');
        if self.eat('}') {
            out.push('}');
            return Some(());
        }
        loop {
            self.skip_space();
            let key = match self.peek()? {
                '"' | '\'' => self.quoted()?,
                _ => self.word(),
            };
            if key.is_empty() || !self.eat(':') {
                return None;
            }
            push_json_string(out, &key);
            out.push(':');
            self.value(out, depth + 1)?;
            if self.eat('}') {
                out.push('}');
                return Some(());
            }
            if !self.eat(',') {
                return None;
            }
            out.push(',');
        }
    }

    fn list(&mut self, out: &mut String, depth: usize) -> Option<()> {
        self.at += 1;
        // A typed array: `[I;1,2]`.
        if matches!(self.peek(), Some('B' | 'I' | 'L')) && self.chars.get(self.at + 1) == Some(&';')
        {
            self.at += 2;
        }
        out.push('[');
        if self.eat(']') {
            out.push(']');
            return Some(());
        }
        loop {
            self.value(out, depth + 1)?;
            if self.eat(']') {
                out.push(']');
                return Some(());
            }
            if !self.eat(',') {
                return None;
            }
            out.push(',');
        }
    }

    fn quoted(&mut self) -> Option<String> {
        let quote = self.peek()?;
        self.at += 1;
        let mut s = String::new();
        loop {
            let c = self.peek()?;
            self.at += 1;
            match c {
                c if c == quote => return Some(s),
                '\\' => {
                    let e = self.peek()?;
                    self.at += 1;
                    s.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        's' => ' ',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'x' | 'u' | 'U' => self.hex(match e {
                            'x' => 2,
                            'u' => 4,
                            _ => 8,
                        })?,
                        e => e,
                    });
                }
                c => s.push(c),
            }
        }
    }

    fn hex(&mut self, len: usize) -> Option<char> {
        let digits: String = self.chars.get(self.at..self.at + len)?.iter().collect();
        self.at += len;
        u32::from_str_radix(&digits, 16)
            .ok()
            .and_then(char::from_u32)
    }

    fn word(&mut self) -> String {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
        {
            self.at += 1;
        }
        self.chars
            .get(start..self.at)
            .unwrap_or_default()
            .iter()
            .collect()
    }
}

/// An unquoted SNBT word as a JSON scalar: a number without its suffix, a boolean, or a string.
fn scalar(word: &str) -> String {
    if word.eq_ignore_ascii_case("true") {
        return "true".to_owned();
    }
    if word.eq_ignore_ascii_case("false") {
        return "false".to_owned();
    }
    let digits = word
        .strip_suffix(['b', 'B', 's', 'S', 'l', 'L', 'f', 'F', 'd', 'D'])
        .unwrap_or(word);
    let digits = digits.replace('_', "");
    if digits.parse::<i64>().is_ok() {
        return digits.trim_start_matches('+').to_owned();
    }
    if let Ok(f) = digits.parse::<f64>()
        && f.is_finite()
        && digits.contains(|c: char| c.is_ascii_digit())
    {
        return format!("{f:?}");
    }
    let mut s = String::new();
    push_json_string(&mut s, word);
    s
}
