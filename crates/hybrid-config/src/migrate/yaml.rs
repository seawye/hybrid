//! The YAML subset of Bukkit, Spigot, Paper and Multiverse configuration files.

/// A YAML document as Bukkit, Spigot, Paper and Multiverse write it (block style): maps,
/// lists of scalars and scalars. Flow collections other than lists of scalars, block scalars
/// and anchors are read as empty values.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Yaml {
    Scalar(String),
    List(Vec<String>),
    Map(Vec<(String, Yaml)>),
}

/// A line with content: its indentation and its text without the indentation.
struct Line<'a> {
    indent: usize,
    text: &'a str,
}

impl Yaml {
    pub(super) fn parse(text: &str) -> Yaml {
        let lines: Vec<Line<'_>> = text
            .lines()
            .filter_map(|raw| {
                let line = raw.trim_end();
                let text = line.trim_start_matches(' ');
                let blank = text.is_empty() || text.starts_with('#');
                let marker = text == "---" || text == "...";
                (!blank && !marker).then(|| Line {
                    indent: line.len() - text.len(),
                    text,
                })
            })
            .collect();
        let mut i = 0;
        match lines.first() {
            Some(first) => Self::block(&lines, &mut i, first.indent),
            None => Yaml::Map(Vec::new()),
        }
    }

    fn is_item(text: &str) -> bool {
        text == "-" || text.starts_with("- ")
    }

    fn skip_deeper(lines: &[Line<'_>], i: &mut usize, indent: usize) {
        while lines.get(*i).is_some_and(|l| l.indent > indent) {
            *i += 1;
        }
    }

    fn block(lines: &[Line<'_>], i: &mut usize, indent: usize) -> Yaml {
        if Self::is_item(lines[*i].text) {
            Self::list(lines, i, indent)
        } else {
            Self::map(lines, i, indent)
        }
    }

    fn list(lines: &[Line<'_>], i: &mut usize, indent: usize) -> Yaml {
        let mut items = Vec::new();
        while let Some(line) = lines.get(*i)
            && line.indent == indent
            && Self::is_item(line.text)
        {
            if let Yaml::Scalar(s) = Self::scalar(line.text[1..].trim()) {
                items.push(s);
            }
            *i += 1;
            Self::skip_deeper(lines, i, indent);
        }
        Yaml::List(items)
    }

    fn map(lines: &[Line<'_>], i: &mut usize, indent: usize) -> Yaml {
        let mut entries = Vec::new();
        while let Some(line) = lines.get(*i) {
            if line.indent < indent {
                break;
            }
            let Some((key, value)) = (line.indent == indent)
                .then(|| Self::split_key(line.text))
                .flatten()
            else {
                *i += 1;
                Self::skip_deeper(lines, i, line.indent);
                continue;
            };
            *i += 1;
            let node = if value.is_empty() {
                match lines.get(*i) {
                    Some(next) if next.indent > indent => Self::block(lines, i, next.indent),
                    Some(next) if next.indent == indent && Self::is_item(next.text) => {
                        Self::list(lines, i, indent)
                    }
                    _ => Yaml::Scalar(String::new()),
                }
            } else {
                // Continuation lines of a long scalar are deeper.
                Self::skip_deeper(lines, i, indent);
                Self::scalar(value)
            };
            entries.push((key, node));
        }
        Yaml::Map(entries)
    }

    /// `key: value` (also a quoted key, or `key:` at the end of the line).
    fn split_key(text: &str) -> Option<(String, &str)> {
        if let Some(quote) = text.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let end = text[1..].find(quote)? + 1;
            let rest = text[end + 1..].strip_prefix(':')?;
            return Some((text[1..end].to_owned(), rest.trim()));
        }
        if let Some(at) = text.find(": ") {
            return Some((text[..at].to_owned(), text[at + 2..].trim()));
        }
        text.strip_suffix(':').map(|k| (k.to_owned(), ""))
    }

    fn scalar(value: &str) -> Yaml {
        let value = value.trim();
        if let Some(rest) = value.strip_prefix('"') {
            let mut out = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some(other) => out.push(other),
                        None => {}
                    },
                    c => out.push(c),
                }
            }
            return Yaml::Scalar(out);
        }
        if let Some(rest) = value.strip_prefix('\'') {
            let mut out = String::new();
            let mut chars = rest.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                        out.push('\'');
                    } else {
                        break;
                    }
                } else {
                    out.push(c);
                }
            }
            return Yaml::Scalar(out);
        }
        let value = value.find(" #").map_or(value, |at| value[..at].trim_end());
        if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            return Yaml::List(
                inner
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| match Self::scalar(s) {
                        Yaml::Scalar(s) => Some(s),
                        _ => None,
                    })
                    .collect(),
            );
        }
        if value.starts_with('{') {
            return Yaml::Map(Vec::new());
        }
        if value.starts_with(['|', '>', '&', '*', '!']) {
            return Yaml::Scalar(String::new());
        }
        Yaml::Scalar(value.to_owned())
    }

    /// The value at `path`.
    pub(super) fn at(&self, path: &[&str]) -> Option<&Yaml> {
        let mut node = self;
        for key in path {
            let Yaml::Map(entries) = node else {
                return None;
            };
            node = &entries.iter().find(|(k, _)| k == key)?.1;
        }
        Some(node)
    }

    pub(super) fn text(&self) -> Option<&str> {
        match self {
            Yaml::Scalar(s) => Some(s),
            _ => None,
        }
    }

    pub(super) fn bool(&self) -> Option<bool> {
        match self.text()? {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }
    }

    /// The value as the log shows it.
    pub(super) fn describe(&self) -> String {
        match self {
            Yaml::Scalar(s) => s.clone(),
            Yaml::List(items) => format!("[{}]", items.join(", ")),
            Yaml::Map(_) => "{...}".to_owned(),
        }
    }

    /// The dotted paths of every value (lists and empty maps count as one value).
    pub(super) fn leaves(&self, prefix: &str, out: &mut Vec<String>) {
        match self {
            Yaml::Map(entries) if !entries.is_empty() => {
                for (key, value) in entries {
                    let path = if prefix.is_empty() {
                        key.clone()
                    } else {
                        format!("{prefix}.{key}")
                    };
                    value.leaves(&path, out);
                }
            }
            _ if !prefix.is_empty() => out.push(prefix.to_owned()),
            _ => {}
        }
    }
}

/// What makes a Bukkit, Spigot or Paper file no valid YAML (#721): its line (from 1) and the
/// problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YamlError {
    /// The line, from 1.
    pub line: usize,
    /// What is wrong.
    pub problem: &'static str,
}

impl std::fmt::Display for YamlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.problem)
    }
}

/// Where a line is in the document, for [`yaml_error`].
#[derive(Default)]
struct Check {
    /// Lines deeper than this column are not checked (block scalars, quoted values over
    /// several lines, anchors and tags).
    skip_deeper: Option<usize>,
    /// A plain value of a node at this column may go on on deeper lines.
    scalar_of: Option<usize>,
    /// A key at this column has no value on its line: a deeper line starts it.
    block_of: Option<usize>,
    /// A flow list or map is open: the line it opened on and its depth.
    flow: Option<(usize, i32)>,
}

/// The first error of `text` that makes it no valid YAML, as far as the block style Bukkit,
/// Spigot and Paper write goes: a tab in the indentation, a `key: value` inside the plain value
/// of the line above, a line that is neither `key: value`, `- item` nor the value of the key
/// above, and a flow list or map (`[`, `{`) that is not closed. What it does not follow
/// (block scalars, quoted values over several lines, anchors, tags, explicit keys) is skipped,
/// so `None` means "no error found".
pub fn yaml_error(text: &str) -> Option<YamlError> {
    let mut check = Check::default();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (n, raw) in text.lines().enumerate() {
        let line = n + 1;
        if let Some((_, depth)) = &mut check.flow {
            *depth += flow_depth(raw);
            if *depth <= 0 {
                check.flow = None;
            }
            continue;
        }
        let raw = raw.trim_end();
        let spaces = raw.len() - raw.trim_start_matches(' ').len();
        let content = raw.trim_start_matches([' ', '\t']);
        if content.is_empty() || check.skip_deeper.is_some_and(|k| spaces > k) {
            continue;
        }
        check.skip_deeper = None;
        if content.starts_with('#')
            || content.starts_with('%')
            || content == "---"
            || content == "..."
        {
            continue;
        }
        let problem = |problem| Some(YamlError { line, problem });
        if raw.len() - content.len() != spaces {
            return problem("a tab in the indentation (YAML indents with spaces only)");
        }
        if let Some(k) = check.scalar_of
            && spaces > k
        {
            let plain = content.find(" #").map_or(content, |at| &content[..at]);
            if key_value(plain).is_some() {
                return problem(
                    "a `key: value` inside the value of the line above (mapping values are not \
                     allowed here)",
                );
            }
            continue;
        }
        check.scalar_of = None;
        let opened = check.block_of.take().is_some_and(|k| spaces > k);
        if let Err(p) = check.node(content, spaces, opened, line) {
            return problem(p);
        }
    }
    check.flow.map(|(line, _)| YamlError {
        line,
        problem: "a flow list or map (`[` or `{`) that is never closed",
    })
}

impl Check {
    /// Checks the node `content` of a line indented by `spaces`; `opened`: it is the value of
    /// the key above.
    fn node(
        &mut self,
        content: &str,
        spaces: usize,
        opened: bool,
        line: usize,
    ) -> Result<(), &'static str> {
        let mut rest = content;
        let mut column = spaces;
        let mut item = false;
        while rest == "-" || rest.starts_with("- ") {
            item = true;
            let after = rest[1..].trim_start_matches(' ');
            column += rest.len() - after.len();
            rest = after;
        }
        if rest.is_empty() || rest.starts_with('#') {
            self.block_of = Some(spaces);
            return Ok(());
        }
        if rest.starts_with(['?', '&', '*', '!', '|', '>']) {
            self.skip_deeper = Some(spaces);
            return Ok(());
        }
        if !rest.starts_with(['[', '{'])
            && let Some(value) = key_value(rest)
        {
            let value = value.trim();
            if value.is_empty() || value.starts_with('#') {
                self.block_of = Some(column);
                return Ok(());
            }
            return self.value(value, column, line);
        }
        if !item && !opened && !rest.starts_with(['[', '{']) {
            return Err(
                "neither `key: value`, `- item` nor the value of the key above (could \
                        not find the expected ':')",
            );
        }
        // A scalar of its own: an item's, or the value of the key above (which goes on below it).
        let parent = if item {
            spaces
        } else {
            spaces.saturating_sub(1)
        };
        self.value(rest, parent, line)
    }

    /// The value `value` of a node at `column`.
    fn value(&mut self, value: &str, column: usize, line: usize) -> Result<(), &'static str> {
        if value.starts_with(['|', '>', '&', '*', '!']) {
            self.skip_deeper = Some(column);
        } else if let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') {
            if closing_quote(&value[1..], quote).is_none() {
                self.skip_deeper = Some(column);
            }
        } else if value.starts_with(['[', '{']) {
            let depth = flow_depth(value);
            if depth < 0 {
                return Err("a `]` or `}` without its `[` or `{`");
            }
            if depth > 0 {
                self.flow = Some((line, depth));
            }
        } else {
            self.scalar_of = Some(column);
        }
        Ok(())
    }
}

/// The value after the `key:` of `text` (a plain or quoted key); `None` when it is no key.
fn key_value(text: &str) -> Option<&str> {
    if let Some(quote) = text.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let end = closing_quote(&text[1..], quote)? + 1;
        let rest = text[end + 1..].trim_start_matches(' ').strip_prefix(':')?;
        return (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some(rest);
    }
    if let Some(at) = text.find(": ").or_else(|| text.find(":\t")) {
        return Some(&text[at + 1..]);
    }
    text.ends_with(':').then_some("")
}

/// Where the quote `quote` that closes a quoted scalar is in `text` (after the opening one).
fn closing_quote(text: &str, quote: char) -> Option<usize> {
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if quote == '"' && c == '\\' {
            chars.next();
        } else if c == quote {
            if quote == '\'' && chars.peek().is_some_and(|(_, c)| *c == '\'') {
                chars.next();
            } else {
                return Some(at);
            }
        }
    }
    None
}

/// How many flow lists and maps `text` opens (negative: closes), outside quotes and comments.
fn flow_depth(text: &str) -> i32 {
    let mut depth = 0;
    let mut quote = None;
    let mut chars = text.chars().peekable();
    let mut after_space = true;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('"'), '\\') => {
                chars.next();
            }
            (Some('\''), '\'') if chars.peek() == Some(&'\'') => {
                chars.next();
            }
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') if after_space => break,
            (None, '[' | '{') => depth += 1,
            (None, ']' | '}') => depth -= 1,
            _ => {}
        }
        after_space = c == ' ' || c == '\t';
    }
    depth
}
