//! Viewing and changing single keys of `hybrid.toml` while the server runs
//! (`/hybrid config`, #615): key paths, value parsing and validation against the rule
//! catalogue, where a value comes from, and edits of the file text that keep its comments,
//! order and formatting.
//!
//! A key is a rule's dotted key (`performance.threads.compute`), `profile`, or a world rule in a
//! world's section: `worlds.<dimension>.<key>` (`worlds.minecraft:the_nether.spawning.x`, the
//! `minecraft:` namespace may be left out, a dimension with dots is written in quotes:
//! `worlds."pack:a.b".<key>`).

use hybrid_platform::fs;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

use crate::{
    Config, EnvOverrides, Profile, RuleInfo, RuleSet, ServerProperties, ServerRules, ValueType,
    WorldRules, env_name, write_private,
};

/// The top-level key that selects the profile.
pub const PROFILE_KEY: &str = "profile";

/// What a key names.
#[derive(Clone, Copy, Debug)]
pub enum Entry {
    /// `profile`.
    Profile,
    /// A rule of the catalogue; `world` is true for a [`WorldRules`] rule.
    Rule {
        /// The rule.
        info: &'static RuleInfo,
        /// Whether it is a world rule (one a world's section can override).
        world: bool,
    },
}

impl PartialEq for Entry {
    fn eq(&self, other: &Entry) -> bool {
        match (self, other) {
            (Entry::Profile, Entry::Profile) => true,
            (Entry::Rule { info: a, .. }, Entry::Rule { info: b, .. }) => a.key == b.key,
            _ => false,
        }
    }
}

/// A key of `hybrid.toml`, parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyPath {
    /// The world section the key is in (`worlds."<dimension>"`), `None` for the top level.
    pub world: Option<String>,
    /// What the key names.
    pub entry: Entry,
}

/// The rule of `key` in the catalogue, and whether it is a world rule.
pub fn rule(key: &str) -> Option<(&'static RuleInfo, bool)> {
    ServerRules::RULES
        .iter()
        .find(|r| r.key == key)
        .map(|r| (r, false))
        .or_else(|| {
            WorldRules::RULES
                .iter()
                .find(|r| r.key == key)
                .map(|r| (r, true))
        })
}

/// Every rule of the catalogue with whether it is a world rule, in catalogue order.
pub fn rules() -> impl Iterator<Item = (&'static RuleInfo, bool)> {
    ServerRules::RULES
        .iter()
        .map(|r| (r, false))
        .chain(WorldRules::RULES.iter().map(|r| (r, true)))
}

impl KeyPath {
    /// Parses a key as typed in a command.
    pub fn parse(text: &str) -> Result<KeyPath, String> {
        let text = text.trim();
        let (world, key) = match text
            .strip_prefix("worlds.")
            .filter(|_| rule(text).is_none())
        {
            Some(rest) => {
                let (dimension, key) = split_dimension(rest)
                    .ok_or_else(|| format!("{text}: expected worlds.<dimension>.<key>"))?;
                let dimension = hybrid_data::ident::qualify(dimension).into_owned();
                (Some(dimension), key)
            }
            None => (None, text),
        };
        if key == PROFILE_KEY {
            return match world {
                None => Ok(KeyPath {
                    world,
                    entry: Entry::Profile,
                }),
                Some(_) => Err("profile cannot be set per world".to_owned()),
            };
        }
        match rule(key) {
            Some((_, false)) if world.is_some() => {
                Err(format!("{key} is server-wide and cannot be set per world"))
            }
            Some((info, is_world)) => Ok(KeyPath {
                world,
                entry: Entry::Rule {
                    info,
                    world: is_world,
                },
            }),
            None => Err(format!("unknown key {key}")),
        }
    }

    /// The rule key (`profile` for the profile), without the world section.
    pub fn key(&self) -> &'static str {
        match self.entry {
            Entry::Profile => PROFILE_KEY,
            Entry::Rule { info, .. } => info.key,
        }
    }

    /// The rule, `None` for `profile`.
    pub fn info(&self) -> Option<&'static RuleInfo> {
        match self.entry {
            Entry::Profile => None,
            Entry::Rule { info, .. } => Some(info),
        }
    }

    /// The key as commands show it: `worlds.<dimension>.<key>` for a world's section.
    pub fn display(&self) -> String {
        match &self.world {
            Some(dimension) if dimension.contains('.') => {
                format!("worlds.\"{dimension}\".{}", self.key())
            }
            Some(dimension) => format!("worlds.{dimension}.{}", self.key()),
            None => self.key().to_owned(),
        }
    }

    /// The path of tables and the key in the TOML document.
    pub fn toml_path(&self) -> Vec<String> {
        let mut path = Vec::new();
        if let Some(dimension) = &self.world {
            path.push("worlds".to_owned());
            path.push(dimension.clone());
        }
        path.extend(self.key().split('.').map(str::to_owned));
        path
    }

    /// Whether the key is a secret (its value is never shown).
    pub fn secret(&self) -> bool {
        self.info().is_some_and(|i| i.secret)
    }

    /// Whether a change only takes effect after a restart.
    pub fn restart(&self) -> bool {
        self.info().is_some_and(|i| i.restart)
    }
}

/// Splits `<dimension>.<key>` (the dimension quoted when it has dots).
fn split_dimension(rest: &str) -> Option<(&str, &str)> {
    if let Some(quoted) = rest.strip_prefix('"') {
        let (dimension, after) = quoted.split_once('"')?;
        let key = after.strip_prefix('.')?;
        return (!dimension.is_empty() && !key.is_empty()).then_some((dimension, key));
    }
    // A namespace has no dots; the path of a dimension without quotes has none either.
    let (dimension, key) = rest.split_once('.')?;
    (!dimension.is_empty() && !key.is_empty()).then_some((dimension, key))
}

/// Where the value of a key comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// An environment variable, by name: it wins over the file.
    Env(String),
    /// The top level of `hybrid.toml`.
    File,
    /// The world's section of `hybrid.toml`.
    WorldSection,
    /// The profile's value, lowered for weak hardware (`performance.hardware.auto-adapt`).
    Hardware,
    /// The profile's value.
    Profile,
}

/// The environment variable that overrides `path` in this process, with its value.
pub fn env_override(path: &KeyPath) -> Option<(String, String)> {
    let (name, fixed) = match path.entry {
        Entry::Profile => ("HYBRID_PROFILE".to_owned(), false),
        Entry::Rule { info, .. } => (
            env_name(info.key),
            info.value.ty == ValueType::Bool || !info.value.choices.is_empty(),
        ),
    };
    let (name, value) = match crate::variable(&name).filter(|v| !v.is_empty()) {
        Some(value) => (name, value),
        None => match path.entry {
            Entry::Rule { info, .. } => {
                let former = crate::former_env_name(info.key)?;
                let value = crate::variable(&former)?;
                (former, value)
            }
            Entry::Profile => return None,
        },
    };
    // Like `EnvOverrides`: empty is ignored, so is `default` for a fixed set of values.
    (!(value.is_empty() || fixed && value == "default")).then_some((name, value))
}

/// The value of `path` in `config`.
pub fn current(config: &Config, path: &KeyPath) -> Option<toml::Value> {
    match (&path.entry, &path.world) {
        (Entry::Profile, _) => Some(toml::Value::String(config.profile.name().to_owned())),
        (Entry::Rule { world: true, .. }, Some(dimension)) => {
            config.world_rules(dimension).get(path.key())
        }
        _ => config.value(path.key()),
    }
}

/// The value of `path` in `profile`.
pub fn profile_value(profile: Profile, path: &KeyPath) -> Option<toml::Value> {
    match path.entry {
        Entry::Profile => Some(toml::Value::String(Profile::default().name().to_owned())),
        Entry::Rule { world: false, info } => ServerRules::for_profile(profile).get(info.key),
        Entry::Rule { world: true, info } => WorldRules::for_profile(profile).get(info.key),
    }
}

/// Where the value of `path` in `config` comes from.
pub fn source(config: &Config, path: &KeyPath) -> Source {
    if let Some((name, _)) = env_override(path) {
        return Source::Env(name);
    }
    let key = path.key();
    if matches!(path.entry, Entry::Profile) {
        return Source::File;
    }
    if let Some(dimension) = &path.world
        && config.is_explicit_in(dimension, key)
    {
        return Source::WorldSection;
    }
    if config.is_explicit(key) {
        return Source::File;
    }
    if current(config, path) == profile_value(config.profile, path) {
        Source::Profile
    } else {
        Source::Hardware
    }
}

/// What `path` accepts, in words: `true or false`, `one of a, b`, `a whole number from 0 to
/// 10 or "auto"`.
pub fn allowed(path: &KeyPath) -> String {
    let Some(info) = path.info() else {
        let names: Vec<&str> = Profile::ALL.iter().map(|p| p.name()).collect();
        return format!("one of {}", names.join(", "));
    };
    let shape = info.value;
    if !shape.choices.is_empty() {
        return format!("one of {}", shape.choices.join(", "));
    }
    let mut text = match shape.ty {
        ValueType::Bool => "true or false".to_owned(),
        ValueType::Integer => "a whole number".to_owned(),
        ValueType::Number => "a number".to_owned(),
        ValueType::Text => "a text".to_owned(),
    };
    if let Some((min, max)) = info.range {
        let _ = write!(text, " from {min} to {max}");
    }
    if let Some(keyword) = shape.keyword {
        let _ = write!(text, " or \"{keyword}\"");
    }
    text
}

/// The values to suggest for `path`: the fixed ones (booleans, choices, keywords).
pub fn suggested_values(path: &KeyPath) -> Vec<String> {
    let Some(info) = path.info() else {
        return Profile::ALL.iter().map(|p| p.name().to_owned()).collect();
    };
    let shape = info.value;
    let mut values: Vec<String> = shape.choices.iter().map(|c| (*c).to_owned()).collect();
    if shape.ty == ValueType::Bool && shape.choices.is_empty() {
        values.extend(["true".to_owned(), "false".to_owned()]);
    }
    if let Some(keyword) = shape.keyword {
        values.push(keyword.to_owned());
    }
    if let Some((min, max)) = info.range
        && matches!(shape.ty, ValueType::Integer | ValueType::Number)
    {
        values.extend([min.to_string(), max.to_string()]);
    }
    values
}

/// Parses `text` as a value of `path` and checks it: the value as it is written to the file,
/// or an error naming what is allowed.
pub fn parse_value(path: &KeyPath, text: &str) -> Result<toml::Value, String> {
    let text = text.trim();
    let fail = |e: &str| format!("{e}; allowed: {}", allowed(path));
    let Some(info) = path.info() else {
        return Profile::parse(text)
            .map(|p| toml::Value::String(p.name().to_owned()))
            .ok_or_else(|| fail(&format!("unknown profile {text:?}")));
    };
    let shape = info.value;
    let unquoted = text
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .map(str::to_owned);
    let candidate = if let Some(s) = unquoted {
        toml::Value::String(s)
    } else if let Some(word) = shape
        .choices
        .iter()
        .chain(shape.keyword.iter())
        .find(|c| c.eq_ignore_ascii_case(text))
    {
        toml::Value::String((*word).to_owned())
    } else if shape.ty == ValueType::Text && !text.starts_with('[') {
        toml::Value::String(text.to_owned())
    } else if shape.ty == ValueType::Bool {
        match text.to_ascii_lowercase().as_str() {
            "true" => toml::Value::Boolean(true),
            "false" => toml::Value::Boolean(false),
            _ => return Err(fail(&format!("{text:?} is not a boolean"))),
        }
    } else {
        // A number (or a list): TOML's own syntax.
        format!("v = {text}")
            .parse::<toml::Table>()
            .ok()
            .and_then(|mut t| t.remove("v"))
            .ok_or_else(|| fail(&format!("{text:?} is not a valid value")))?
    };
    if !shape.choices.is_empty()
        && !candidate
            .as_str()
            .is_some_and(|s| shape.choices.contains(&s))
    {
        return Err(fail(&format!("{text:?} is not allowed")));
    }
    canonical(info.key, &candidate).map_err(|e| fail(&e))
}

/// `value` checked by the rule `key` and written the way the rule writes it.
fn canonical(key: &str, value: &toml::Value) -> Result<toml::Value, String> {
    let mut server = ServerRules::for_profile(Profile::Vanilla);
    if server.set(key, value)? {
        return server.get(key).ok_or_else(|| format!("unknown key {key}"));
    }
    let mut world = WorldRules::for_profile(Profile::Vanilla);
    if world.set(key, value)? {
        return world.get(key).ok_or_else(|| format!("unknown key {key}"));
    }
    Err(format!("unknown key {key}"))
}

/// `value` of `path` as commands may show it: `<redacted>` for a secret that is set.
pub fn shown(path: &KeyPath, value: &toml::Value) -> String {
    let empty = match value {
        toml::Value::String(s) => s.is_empty(),
        toml::Value::Array(a) => a.is_empty(),
        _ => false,
    };
    if path.secret() && !empty {
        "<redacted>".to_owned()
    } else {
        value.to_string()
    }
}

/// The value of `path` in the file text, if it sets it.
pub fn file_value(text: &str, path: &KeyPath) -> Option<toml::Value> {
    let table: toml::Table = text.parse().ok()?;
    lookup(&table, &path.toml_path()).cloned()
}

fn lookup<'a>(table: &'a toml::Table, path: &[String]) -> Option<&'a toml::Value> {
    let (last, parents) = path.split_last()?;
    let mut table = table;
    for part in parents {
        table = table.get(part)?.as_table()?;
    }
    table.get(last)
}

/// `table` with `path` set to `value` (`None` removes it), for checking an edit of the text.
fn expected(mut table: toml::Table, path: &[String], value: Option<&toml::Value>) -> toml::Table {
    fn walk(table: &mut toml::Table, path: &[String], value: Option<&toml::Value>) {
        let Some((first, rest)) = path.split_first() else {
            return;
        };
        if rest.is_empty() {
            match value {
                Some(v) => {
                    table.insert(first.clone(), v.clone());
                }
                None => {
                    table.remove(first);
                }
            }
            return;
        }
        if value.is_none() && !table.contains_key(first) {
            return;
        }
        let inner = table
            .entry(first.clone())
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if let toml::Value::Table(inner) = inner {
            walk(inner, rest, value);
        }
    }
    walk(&mut table, path, value);
    table
}

/// The file text with `path` set to `value`. Comments, order and formatting stay: a value that
/// is set is replaced in place, a key that is commented out in its table (`#key = ...`, as in
/// the generated file) is uncommented, any other key is added to its table.
pub fn set_in_text(text: &str, path: &KeyPath, value: &toml::Value) -> Result<String, String> {
    let parts = path.toml_path();
    let old: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let want = expected(old, &parts, Some(value));
    let repr = value.to_string();
    let candidates = [
        replace_value(text, &parts, &repr),
        uncomment(text, &parts, &repr),
    ];
    for candidate in candidates.into_iter().flatten() {
        if candidate.parse::<toml::Table>().ok().as_ref() == Some(&want) {
            return Ok(candidate);
        }
    }
    let edited = insert(text, &parts, &repr)?;
    match edited.parse::<toml::Table>() {
        Ok(table) if table == want => Ok(edited),
        _ => Err(format!(
            "cannot write {} into {}",
            path.display(),
            crate::HYBRID_FILE
        )),
    }
}

/// The file text without `path`; `None` if the file does not set it. A key on a line of its
/// own is commented out with `default` (as in the generated file), so its documentation stays.
pub fn reset_in_text(
    text: &str,
    path: &KeyPath,
    default: Option<&toml::Value>,
) -> Result<Option<String>, String> {
    let parts = path.toml_path();
    let old: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    if lookup(&old, &parts).is_none() {
        return Ok(None);
    }
    let want = expected(old, &parts, None);
    if let Some(candidate) = comment_out(text, &parts, default)
        && candidate.parse::<toml::Table>().ok().as_ref() == Some(&want)
    {
        return Ok(Some(candidate));
    }
    let edited = remove(text, &parts)?;
    match edited.parse::<toml::Table>() {
        Ok(table) if table == want => Ok(Some(edited)),
        _ => Err(format!(
            "cannot remove {} from {}",
            path.display(),
            crate::HYBRID_FILE
        )),
    }
}

/// The file text without the key at `parts`, which no rule reads any more; `None` if the file
/// does not set it.
pub(crate) fn drop_in_text(text: &str, parts: &[String]) -> Result<Option<String>, String> {
    let old: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    if lookup(&old, parts).is_none() {
        return Ok(None);
    }
    remove(text, parts).map(Some)
}

/// The file text with the table `old` inside the table at `parent` renamed to `new`; its
/// comments and place stay. A key set under both names keeps the value under `new`. `None` if
/// the file does not set `old`.
pub(crate) fn rename_in_text(
    text: &str,
    parent: &[String],
    old: &str,
    new: &str,
) -> Result<Option<String>, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for part in parent {
        let Some(inner) = table
            .get_mut(part)
            .and_then(toml_edit::Item::as_table_like_mut)
        else {
            return Ok(None);
        };
        table = inner;
    }
    let Some(item) = table.remove(old) else {
        return Ok(None);
    };
    if let Some(target) = table.get_mut(new) {
        let target = target
            .as_table_like_mut()
            .ok_or_else(|| format!("{new} is not a table"))?;
        let source = item
            .as_table_like()
            .ok_or_else(|| format!("{old} is not a table"))?;
        for (key, value) in source.iter() {
            if !target.contains_key(key) {
                target.insert(key, value.clone());
            }
        }
    } else {
        table.insert(new, item);
    }
    Ok(Some(doc.to_string()))
}

/// The span of the value at `path` in the parsed document.
fn value_span(text: &str, parts: &[String]) -> Option<std::ops::Range<usize>> {
    let doc = toml_edit::Document::parse(text).ok()?;
    let (last, parents) = parts.split_last()?;
    let mut table: &dyn toml_edit::TableLike = doc.as_table();
    for part in parents {
        table = table.get(part)?.as_table_like()?;
    }
    match table.get(last)? {
        toml_edit::Item::Value(v) => v.span(),
        _ => None,
    }
}

fn replace_value(text: &str, parts: &[String], repr: &str) -> Option<String> {
    let span = value_span(text, parts)?;
    let mut out = String::with_capacity(text.len().saturating_add(repr.len()));
    out.push_str(text.get(..span.start)?);
    out.push_str(repr);
    out.push_str(text.get(span.end..)?);
    Some(out)
}

/// The byte range of the body of the table `[header]` (from the line after its header to the
/// next header).
fn table_body(text: &str, header: &[String]) -> Option<std::ops::Range<usize>> {
    let doc = toml_edit::Document::parse(text).ok()?;
    let mut table: &dyn toml_edit::TableLike = doc.as_table();
    let mut last = None;
    for part in header {
        let item = table.get(part)?;
        last = item.as_table();
        table = item.as_table_like()?;
    }
    let span = last?.span()?;
    let start = text
        .get(span.end..)?
        .find('\n')?
        .saturating_add(span.end + 1);
    let mut end = text.len();
    let mut at = start;
    for line in text.get(start..)?.split_inclusive('\n') {
        if line.trim_start().starts_with('[') {
            end = at;
            break;
        }
        at = at.saturating_add(line.len());
    }
    Some(start..end)
}

fn uncomment(text: &str, parts: &[String], repr: &str) -> Option<String> {
    let (name, header) = parts.split_last()?;
    let body = table_body(text, header)?;
    let mut at = body.start;
    for line in text.get(body.clone())?.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let indent = line.len().saturating_sub(trimmed.len());
        if let Some(rest) = trimmed.strip_prefix('#')
            && let Some(rest) = rest.trim_start().strip_prefix(name.as_str())
            && rest.trim_start().starts_with('=')
        {
            let end = at.saturating_add(line.trim_end_matches(['\n', '\r']).len());
            let mut out = String::with_capacity(text.len());
            out.push_str(text.get(..at.saturating_add(indent))?);
            let _ = write!(out, "{name} = {repr}");
            out.push_str(text.get(end..)?);
            return Some(out);
        }
        at = at.saturating_add(line.len());
    }
    None
}

fn comment_out(text: &str, parts: &[String], default: Option<&toml::Value>) -> Option<String> {
    let span = value_span(text, parts)?;
    let line_start = text.get(..span.start)?.rfind('\n').map_or(0, |i| i + 1);
    let head = text.get(line_start..span.start)?;
    let value = text.get(span.clone())?;
    // Only a `key = value` line of its own, not a value inside an inline table or an array.
    if value.contains('\n') || head.matches('=').count() != 1 || head.contains(['{', '[', ',']) {
        return None;
    }
    let indent = head.len().saturating_sub(head.trim_start().len());
    let repr = default.map_or_else(|| value.to_owned(), toml::Value::to_string);
    let mut out = String::with_capacity(text.len());
    out.push_str(text.get(..line_start.saturating_add(indent))?);
    out.push('#');
    out.push_str(head.get(indent..)?);
    out.push_str(&repr);
    out.push_str(text.get(span.end..)?);
    Some(out)
}

fn insert(text: &str, parts: &[String], repr: &str) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let value: toml_edit::Value = repr.parse().map_err(|e| format!("{e}"))?;
    let (last, parents) = parts.split_last().ok_or("empty key")?;
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for part in parents {
        let item = table.entry(part).or_insert_with(|| {
            let mut t = toml_edit::Table::new();
            t.set_implicit(true);
            toml_edit::Item::Table(t)
        });
        table = item
            .as_table_like_mut()
            .ok_or_else(|| format!("{part} is not a table"))?;
    }
    table.insert(last, toml_edit::Item::Value(value));
    Ok(doc.to_string())
}

fn remove(text: &str, parts: &[String]) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    let (last, parents) = parts.split_last().ok_or("empty key")?;
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for part in parents {
        table = table
            .get_mut(part)
            .and_then(toml_edit::Item::as_table_like_mut)
            .ok_or_else(|| format!("{part} is not a table"))?;
    }
    table.remove(last);
    Ok(doc.to_string())
}

/// Checks that `text` is a valid `hybrid.toml` (with this process's environment
/// overrides left out).
pub fn validate(text: &str) -> Result<(), String> {
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    Config::from_parts(ServerProperties::default(), table, &EnvOverrides::default()).map(|_| ())
}

/// Writes `text` to `path` atomically: into a temporary file next to it, which then replaces
/// it. The file keeps its permissions (a new one is readable only by its owner).
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = std::path::PathBuf::from(temp);
    // A leftover of an interrupted write would keep its own permissions.
    let _ = fs::remove_file(&temp);
    write_private(&temp, text)?;
    if let Ok(meta) = fs::metadata(path)
        && let Err(e) = fs::set_permissions(&temp, meta.permissions())
        // Systems without permissions (WASI in a browser tab) have nothing to keep.
        && e.kind() != io::ErrorKind::Unsupported
    {
        return Err(e);
    }
    // Flushing needs a handle with write access: on Windows `FlushFileBuffers` on a read-only
    // handle fails with "access denied" (os error 5).
    fs::OpenOptions::new().write(true).open(&temp)?.sync_all()?;
    fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> KeyPath {
        KeyPath::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    fn some_rule(world: bool, ty: ValueType) -> &'static RuleInfo {
        rules()
            .find(|(r, w)| {
                *w == world && r.value.ty == ty && r.value.choices.is_empty() && !r.secret
            })
            .map_or_else(|| panic!("no rule of {ty:?}"), |(r, _)| r)
    }

    #[test]
    fn keys_parse_with_worlds_and_profile() {
        let world = some_rule(true, ValueType::Bool);
        let server = some_rule(false, ValueType::Bool);
        assert_eq!(key("profile").entry, Entry::Profile);
        assert_eq!(key(server.key).world, None);
        let nether = key(&format!("worlds.the_nether.{}", world.key));
        assert_eq!(nether.world.as_deref(), Some("minecraft:the_nether"));
        assert_eq!(
            nether.display(),
            format!("worlds.minecraft:the_nether.{}", world.key)
        );
        assert_eq!(key(&nether.display()), nether);
        let dotted = key(&format!("worlds.\"pack:a.b\".{}", world.key));
        assert_eq!(dotted.world.as_deref(), Some("pack:a.b"));
        assert_eq!(key(&dotted.display()), dotted);
        assert_eq!(
            dotted.toml_path().get(..2),
            Some(&["worlds".to_owned(), "pack:a.b".to_owned()][..])
        );
        assert!(KeyPath::parse(&format!("worlds.the_nether.{}", server.key)).is_err());
        assert!(KeyPath::parse("worlds.the_nether.profile").is_err());
        assert!(KeyPath::parse("no.such.key").is_err());
    }

    /// `[worlds]` has rules of the server beside the sections of the worlds.
    #[test]
    fn worlds_rules_of_the_server_stand_beside_the_worlds() {
        let path = key("worlds.separate-values");
        assert_eq!(path.world, None);
        let section = "[worlds.\"minecraft:the_nether\"]\n# nether\n";
        let text = set_in_text(section, &path, &toml::Value::Boolean(true))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(file_value(&text, &path), Some(toml::Value::Boolean(true)));
        validate(&text).unwrap_or_else(|e| panic!("{e}"));
        let table = text.parse().unwrap_or_else(|e| panic!("{e}"));
        let env = EnvOverrides::default();
        let config = Config::from_parts(ServerProperties::default(), table, &env)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(config.server.worlds.separate_values.get(), Some(true));
        assert_eq!(config.server.worlds.separate_time.get(), None);
    }

    #[test]
    fn values_are_checked_against_the_catalogue() {
        let flag = key(some_rule(false, ValueType::Bool).key);
        assert_eq!(parse_value(&flag, "TRUE"), Ok(toml::Value::Boolean(true)));
        let e = parse_value(&flag, "maybe").unwrap_err();
        assert!(e.contains("true or false"), "{e}");
        let ranged = rules()
            .find(|(r, _)| r.value.ty == ValueType::Integer && r.range.is_some())
            .map_or_else(|| panic!("no ranged rule"), |(r, _)| key(r.key));
        let (_, max) = ranged.info().and_then(|i| i.range).unwrap_or_default();
        let e = parse_value(&ranged, &format!("{}", max + 1.0)).unwrap_err();
        assert!(e.contains("out of range") && e.contains("from"), "{e}");
        let choice = rules()
            .find(|(r, _)| !r.value.choices.is_empty())
            .map_or_else(|| panic!("no enumeration"), |(r, _)| key(r.key));
        let first = choice.info().map_or("", |i| i.value.choices[0]);
        assert_eq!(
            parse_value(&choice, &first.to_uppercase()),
            Ok(toml::Value::String(first.to_owned()))
        );
        let e = parse_value(&choice, "nope").unwrap_err();
        assert!(e.contains("one of") && e.contains(first), "{e}");
        assert_eq!(
            parse_value(&key("profile"), "Vanilla"),
            Ok(toml::Value::String("vanilla".to_owned()))
        );
        let keyword = rules()
            .find(|(r, _)| r.value.keyword == Some("auto"))
            .map_or_else(|| panic!("no auto rule"), |(r, _)| key(r.key));
        assert_eq!(
            parse_value(&keyword, "AUTO"),
            Ok(toml::Value::String("auto".to_owned()))
        );
    }

    #[test]
    fn set_and_reset_keep_comments_and_order() {
        let text = crate::default_hybrid_toml();
        let rule = some_rule(false, ValueType::Bool);
        let path = key(rule.key);
        let default =
            profile_value(Profile::default(), &path).unwrap_or(toml::Value::Boolean(false));
        let value = toml::Value::Boolean(!default.as_bool().unwrap_or(false));
        let set = set_in_text(&text, &path, &value).unwrap_or_else(|e| panic!("{e}"));
        // The commented line became the key; every other line stays.
        assert_eq!(set.lines().count(), text.lines().count());
        assert!(
            set.contains(&format!("\n{} = {value}\n", rule.name)),
            "{set}"
        );
        assert_eq!(file_value(&set, &path), Some(value.clone()));
        // Setting it again replaces the value in place.
        let again = set_in_text(&set, &path, &default).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(again.lines().count(), text.lines().count());
        assert_eq!(file_value(&again, &path), Some(default.clone()));
        // Reset comments it out with the default: the generated file again.
        let reset = reset_in_text(&set, &path, Some(&default))
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_default();
        assert_eq!(reset, text);
        assert_eq!(reset_in_text(&text, &path, Some(&default)), Ok(None));
        validate(&set).unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn world_keys_go_into_their_section() {
        let rule = some_rule(true, ValueType::Bool);
        let path = key(&format!("worlds.the_nether.{}", rule.key));
        let text = "# My server\nprofile = \"balanced\" # keep\n\n[worlds.\"minecraft:the_nether\"]\n# nether\n";
        let set =
            set_in_text(text, &path, &toml::Value::Boolean(true)).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            set.starts_with("# My server\nprofile = \"balanced\" # keep\n"),
            "{set}"
        );
        assert_eq!(file_value(&set, &path), Some(toml::Value::Boolean(true)));
        validate(&set).unwrap_or_else(|e| panic!("{e}"));
        let reset = reset_in_text(&set, &path, None)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_default();
        assert_eq!(file_value(&reset, &path), None);
        assert!(reset.contains("profile = \"balanced\" # keep"), "{reset}");
        // A key with a comment after it keeps the comment.
        let inline = format!("[{}]\n{} = true # mine\n", rule.group, rule.name);
        let top = key(rule.key);
        let reset = reset_in_text(&inline, &top, Some(&toml::Value::Boolean(false)))
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_default();
        assert_eq!(
            reset,
            format!("[{}]\n#{} = false # mine\n", rule.group, rule.name)
        );
    }

    #[test]
    fn secrets_are_masked() {
        let secret = rules()
            .find(|(r, _)| r.secret && r.value.ty == ValueType::Text)
            .map_or_else(|| panic!("no secret"), |(r, _)| key(r.key));
        assert_eq!(
            shown(&secret, &toml::Value::String("hunter2".to_owned())),
            "<redacted>"
        );
        assert_eq!(shown(&secret, &toml::Value::String(String::new())), "\"\"");
    }
}
