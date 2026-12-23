//! Plugin translations (`hybrid.translations`): the patterns plugins have for their own
//! text keys, rendered into the texts of the packets a player gets in the player's locale, as
//! Paper renders the translations of Adventure's global translator while it encodes a packet
//! (and as the Open Bukkit Layer does for Java plugins).
//!
//! State owner: [`Translations`], one per host in its packet listeners
//! ([`crate::packets::Packets`]). Plugin calls and package loads change the per-plugin
//! patterns under one lock and publish a new [`Catalog`]; network threads only load the
//! published one. The players' locales come from the `PLAYER_CLIENT_OPTIONS` events, which the
//! host always takes ([`LOCALE_EVENT`]), so a late registration knows them too.
//!
//! Cost: without any pattern the host wants none of the text packets, so none comes here.
//! With patterns, a body is decoded only when a `translate` string in it names a registered
//! key (a byte scan); Vanilla keys and unknown keys pass byte for byte unchanged.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, PoisonError};

use arc_swap::ArcSwap;
use hybrid_abi::network as net;
use hybrid_abi::translations::translation_limits;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_platform::fs;
use memchr::memmem::Finder;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::lockcheck::{CheckedMutex, CheckedRwLock};
use crate::packets::PacketProtocol;

/// The event whose `key` is a player's locale.
pub(crate) const LOCALE_EVENT: u32 = hybrid_abi::events::event::PLAYER_CLIENT_OPTIONS;

/// The locale tried last, and that of a player whose client sent none (Adventure's global
/// default, `Locale.US`).
const FALLBACK: &str = "en_us";

/// The clientbound play packets with texts a client shows (the Layer's list).
pub(crate) const PACKETS: [&str; 16] = [
    "open_screen",
    "boss_event",
    "set_objective",
    "set_score",
    "set_player_team",
    "tab_list",
    "player_info_update",
    "system_chat",
    "player_chat",
    "disguised_chat",
    "set_action_bar_text",
    "set_title_text",
    "set_subtitle_text",
    "player_combat_kill",
    "disconnect",
    "set_entity_data",
];

/// A string tag named `translate` in binary NBT: what every translatable text holds (the
/// Layer's listener filter).
const NEEDLE: &[u8] = b"\x08\x00\x09translate";

static FINDER: LazyLock<Finder<'static>> = LazyLock::new(|| Finder::new(NEEDLE));

/// One piece of a parsed pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(Box<str>),
    /// An argument by index (`usize::MAX` for `%0$s`, which no text has).
    Arg(usize),
}

/// A pattern of Minecraft's language files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    raw: Box<str>,
    /// `None` when the pattern has a `%` that is no placeholder: Vanilla shows it as it is.
    parts: Option<Box<[Part]>>,
}

impl Pattern {
    /// Parses as Vanilla's `TranslatableContents.decomposeTemplate`.
    pub(crate) fn parse(raw: &str) -> Self {
        Self {
            raw: raw.into(),
            parts: parse_parts(raw),
        }
    }

    /// The pattern as written.
    pub(crate) fn raw(&self) -> &str {
        &self.raw
    }

    /// The pieces for `args` arguments; `None` when the text is shown as the raw pattern (an
    /// invalid pattern, an argument index without an argument).
    fn pieces(&self, args: usize) -> Option<&[Part]> {
        let parts = self.parts.as_deref()?;
        parts
            .iter()
            .all(|p| !matches!(p, Part::Arg(i) if *i >= args))
            .then_some(parts)
    }
}

fn parse_parts(raw: &str) -> Option<Box<[Part]>> {
    let b = raw.as_bytes();
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut next = 0usize;
    let mut current = 0;
    while let Some(off) = raw.get(current..).and_then(|s| s.find('%')) {
        let start = current + off;
        text.push_str(raw.get(current..start)?);
        let digits = b[start + 1..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let (index, at) = if digits > 0 && b.get(start + 1 + digits) == Some(&b'$') {
            (
                Some(raw.get(start + 1..start + 1 + digits)?),
                start + 2 + digits,
            )
        } else {
            (None, start + 1)
        };
        match (index, b.get(at)) {
            (None, Some(b'%')) => text.push('%'),
            (None, Some(b's')) => {
                flush(&mut parts, &mut text);
                parts.push(Part::Arg(next));
                next += 1;
            }
            (Some(n), Some(b's')) => {
                flush(&mut parts, &mut text);
                let n: usize = n.parse().ok()?;
                parts.push(Part::Arg(n.checked_sub(1).unwrap_or(usize::MAX)));
            }
            _ => return None,
        }
        current = at + 1;
    }
    text.push_str(raw.get(current..)?);
    flush(&mut parts, &mut text);
    Some(parts.into())
}

fn flush(parts: &mut Vec<Part>, text: &mut String) {
    if !text.is_empty() {
        parts.push(Part::Text(std::mem::take(text).into()));
    }
}

/// A locale's patterns by key.
type Patterns = FxHashMap<Box<str>, Pattern>;

/// What one plugin has.
#[derive(Clone, Debug, Default)]
struct Own {
    plugin: u32,
    default: Option<Box<str>>,
    /// From the package's `lang/` folder, by locale.
    package: FxHashMap<Box<str>, Patterns>,
    /// Registered by calls, by locale; before the package's.
    registered: FxHashMap<Box<str>, Patterns>,
}

impl Own {
    fn get(&self, locale: &str, key: &str) -> Option<&Pattern> {
        self.registered
            .get(locale)
            .and_then(|p| p.get(key))
            .or_else(|| self.package.get(locale).and_then(|p| p.get(key)))
    }

    /// Adventure's `TranslationRegistry.translate`: the locale, its language, the default
    /// locale, `en_us`.
    fn lookup(&self, locale: &str, key: &str) -> Option<&Pattern> {
        let language = locale.split_once('_').map(|(l, _)| l);
        [
            Some(locale),
            language,
            Some(self.default.as_deref().unwrap_or(FALLBACK)),
            Some(FALLBACK),
        ]
        .into_iter()
        .flatten()
        .find_map(|l| self.get(l, key))
    }

    fn keys(&self) -> usize {
        self.package
            .values()
            .chain(self.registered.values())
            .map(HashMap::len)
            .sum()
    }

    fn is_empty(&self) -> bool {
        self.package.is_empty() && self.registered.is_empty()
    }
}

/// The published patterns of every plugin.
#[derive(Debug, Default)]
pub(crate) struct Catalog {
    /// In load order (the order of Adventure's sources), only plugins with patterns.
    plugins: Vec<Arc<Own>>,
    /// Every key any plugin has, for the byte scan.
    keys: FxHashSet<Box<[u8]>>,
}

impl Catalog {
    /// The pattern of `key` for a player of `locale`: the first plugin that has one.
    pub(crate) fn pattern(&self, key: &str, locale: &str) -> Option<&Pattern> {
        if !self.keys.contains(key.as_bytes()) {
            return None;
        }
        self.plugins.iter().find_map(|own| own.lookup(locale, key))
    }

    /// Whether a `translate` string in a packet body names a key of this catalog.
    fn hit(&self, body: &[u8]) -> bool {
        FINDER.find_iter(body).any(|at| {
            let start = at + NEEDLE.len();
            let len = body
                .get(start..start + 2)
                .map_or(0, |b| usize::from(u16::from_be_bytes([b[0], b[1]])));
            body.get(start + 2..start + 2 + len)
                .is_some_and(|key| self.keys.contains(key))
        })
    }

    /// Renders every translatable text of a decoded packet whose key a plugin has; whether
    /// one was.
    fn render(&self, value: &mut Compound, locale: &str) -> bool {
        self.compound(value, locale)
    }

    fn tag(&self, tag: &mut Tag, locale: &str) -> bool {
        match tag {
            Tag::Compound(c) => self.compound(c, locale),
            Tag::List(l) => {
                l.0.iter_mut()
                    .fold(false, |changed, t| self.tag(t, locale) | changed)
            }
            _ => false,
        }
    }

    fn compound(&self, c: &mut Compound, locale: &str) -> bool {
        // Item stacks keep their texts, as on Paper.
        let stack = matches!(c.get("id"), Some(Tag::String(_))) && c.get("components").is_some();
        let mut changed = false;
        for (name, value) in c.iter_mut() {
            if !(stack && name == "components") {
                changed |= self.tag(value, locale);
            }
        }
        let pattern = match c.get("translate") {
            Some(Tag::String(key)) => self.pattern(key, locale),
            _ => None,
        };
        if let Some(pattern) = pattern {
            translate(c, pattern);
            changed = true;
        }
        changed
    }
}

/// Turns a translatable text (its arguments and children rendered) into the text of its
/// pattern, as Adventure's `TranslatableComponentRenderer`: a text with the translatable's
/// style, the pattern's pieces and arguments as children, then its own children.
fn translate(c: &mut Compound, pattern: &Pattern) {
    let args = match c.remove("with") {
        Some(Tag::List(l)) => l.0,
        _ => Vec::new(),
    };
    let children = match c.remove("extra") {
        Some(Tag::List(l)) => l.0,
        _ => Vec::new(),
    };
    c.remove("translate");
    c.remove("fallback");
    c.remove("type");
    let mut extra = Vec::with_capacity(children.len() + 1);
    let content = match pattern.pieces(args.len()) {
        None => pattern.raw().to_owned(),
        Some(parts) if parts.iter().all(|p| matches!(p, Part::Text(_))) => parts
            .iter()
            .map(|p| match p {
                Part::Text(t) => &**t,
                Part::Arg(_) => "",
            })
            .collect(),
        Some(parts) => {
            for part in parts {
                extra.push(match part {
                    Part::Text(t) => text(t.to_string()),
                    Part::Arg(i) => component(args.get(*i).cloned()),
                });
            }
            String::new()
        }
    };
    extra.extend(children.into_iter().map(|t| component(Some(t))));
    c.insert("text", content);
    if !extra.is_empty() {
        c.insert("extra", Tag::List(List(extra)));
    }
}

fn text(content: String) -> Tag {
    Tag::Compound(Compound::new().with("text", content))
}

/// An argument or child as a text component compound.
fn component(tag: Option<Tag>) -> Tag {
    match tag {
        Some(c @ Tag::Compound(_)) => c,
        Some(Tag::String(s)) => text(s),
        Some(Tag::Byte(n)) => text(n.to_string()),
        Some(Tag::Short(n)) => text(n.to_string()),
        Some(Tag::Int(n)) => text(n.to_string()),
        Some(Tag::Long(n)) => text(n.to_string()),
        Some(Tag::Float(n)) => text(n.to_string()),
        Some(Tag::Double(n)) => text(n.to_string()),
        Some(Tag::List(l)) => Tag::Compound(Compound::new().with("text", String::new()).with(
            "extra",
            Tag::List(List(l.0.into_iter().map(|t| component(Some(t))).collect())),
        )),
        _ => text(String::new()),
    }
}

/// A locale name as the host keeps it (`en_us`); `None` when it is none.
pub(crate) fn locale_name(locale: &str) -> Option<Box<str>> {
    let valid = !locale.is_empty()
        && locale.len() <= 32
        && locale
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    valid.then(|| locale.to_ascii_lowercase().replace('-', "_").into())
}

/// The patterns of a JSON object of keys and strings (a Minecraft language file).
pub(crate) fn parse_json(json: &[u8]) -> Result<Patterns, String> {
    let value: serde_json::Value =
        serde_json::from_slice(json).map_err(|e| format!("invalid JSON: {e}"))?;
    let object = value.as_object().ok_or("the JSON is no object of keys")?;
    object
        .iter()
        .map(|(key, value)| {
            value
                .as_str()
                .map(|p| (Box::from(key.as_str()), Pattern::parse(p)))
                .ok_or_else(|| format!("the pattern of {key} is no string"))
        })
        .collect()
}

/// Why a registration was refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    Invalid(String),
    Limit,
}

/// The host's plugin translations (see the module documentation).
#[derive(Debug)]
pub(crate) struct Translations {
    /// The ids of [`PACKETS`] in the server's protocol.
    ids: Vec<i32>,
    /// The per-plugin patterns, sorted by plugin; changed only under this lock.
    plugins: CheckedMutex<Vec<Arc<Own>>>,
    /// The package of each plugin that loaded one, to read its `lang/` again on a restart.
    packages: CheckedMutex<FxHashMap<u32, PathBuf>>,
    catalog: ArcSwap<Catalog>,
    active: AtomicBool,
    /// Each online player's locale, from its client options.
    locales: CheckedRwLock<FxHashMap<u128, Box<str>>>,
}

impl Translations {
    /// Translations for a protocol whose clientbound play packets have the names `names`.
    pub(crate) fn new(names: &[&str]) -> Self {
        let ids = PACKETS
            .iter()
            .filter_map(|p| {
                names
                    .iter()
                    .position(|n| n.strip_prefix("minecraft:").unwrap_or(n) == *p)
            })
            .filter_map(|i| i32::try_from(i).ok())
            .collect();
        Self {
            ids,
            plugins: CheckedMutex::new("translations.plugins", Vec::new()),
            packages: CheckedMutex::new("translations.packages", FxHashMap::default()),
            catalog: ArcSwap::from_pointee(Catalog::default()),
            active: AtomicBool::new(false),
            locales: CheckedRwLock::new("translations.locales", FxHashMap::default()),
        }
    }

    /// Whether any plugin has a pattern.
    #[inline]
    pub(crate) fn active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    /// The ids of the text packets.
    pub(crate) fn ids(&self) -> &[i32] {
        &self.ids
    }

    /// The published catalog.
    pub(crate) fn catalog(&self) -> Arc<Catalog> {
        self.catalog.load_full()
    }

    /// Changes the patterns of `plugin`; whether the host's interest changed (none before or
    /// none after).
    fn change(&self, plugin: u32, f: impl FnOnce(&mut Own)) -> Result<bool, Refused> {
        let mut plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        let at = plugins.partition_point(|o| o.plugin < plugin);
        let mut own = match plugins.get(at) {
            Some(o) if o.plugin == plugin => Own::clone(o),
            _ => Own {
                plugin,
                ..Own::default()
            },
        };
        f(&mut own);
        if own.keys() > translation_limits::MAX_KEYS as usize {
            return Err(Refused::Limit);
        }
        match plugins.get(at) {
            Some(o) if o.plugin == plugin => plugins[at] = Arc::new(own),
            _ => plugins.insert(at, Arc::new(own)),
        }
        Ok(self.publish(&plugins))
    }

    fn publish(&self, plugins: &[Arc<Own>]) -> bool {
        let plugins: Vec<Arc<Own>> = plugins.iter().filter(|o| !o.is_empty()).cloned().collect();
        let keys = plugins
            .iter()
            .flat_map(|o| o.package.values().chain(o.registered.values()))
            .flat_map(HashMap::keys)
            .map(|k| Box::from(k.as_bytes()))
            .collect();
        let active = !plugins.is_empty();
        self.catalog.store(Arc::new(Catalog { plugins, keys }));
        self.active.swap(active, Ordering::AcqRel) != active
    }

    /// `register`: adds patterns of `plugin` for a locale; whether the interest changed.
    pub(crate) fn register(&self, plugin: u32, locale: &str, json: &[u8]) -> Result<bool, Refused> {
        if json.len() > translation_limits::MAX_JSON as usize {
            return Err(Refused::Limit);
        }
        let locale = locale_name(locale)
            .ok_or_else(|| Refused::Invalid(format!("{locale:?} is no locale")))?;
        let patterns = parse_json(json).map_err(Refused::Invalid)?;
        self.change(plugin, |own| {
            own.registered.entry(locale).or_default().extend(patterns);
        })
    }

    /// `set_default_locale`.
    pub(crate) fn set_default(&self, plugin: u32, locale: &str) -> Result<bool, Refused> {
        let locale = locale_name(locale)
            .ok_or_else(|| Refused::Invalid(format!("{locale:?} is no locale")))?;
        self.change(plugin, |own| own.default = Some(locale))
    }

    /// `clear`: removes every pattern of `plugin`; whether the interest changed.
    pub(crate) fn clear(&self, plugin: u32) -> bool {
        self.change(plugin, |own| {
            own.package.clear();
            own.registered.clear();
        })
        .unwrap_or(false)
    }

    /// Reads the `lang/<locale>.json` files of a plugin's package (a directory or a `.soul`
    /// file) before its `load`; whether the interest changed. A broken file is logged and
    /// skipped.
    pub(crate) fn load_package(&self, plugin: u32, package: &Path) -> bool {
        self.packages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(plugin, package.to_path_buf());
        let files = package_files(package);
        if files.is_empty() {
            return false;
        }
        let mut locales: FxHashMap<Box<str>, Patterns> = FxHashMap::default();
        for (name, bytes) in files {
            let Some(locale) = name.strip_suffix(".json").and_then(locale_name) else {
                continue;
            };
            match parse_json(&bytes) {
                Ok(p) => locales.entry(locale).or_default().extend(p),
                Err(e) => log::warn!("{}: lang/{name}: {e}", package.display()),
            }
        }
        self.change(plugin, |own| own.package = locales)
            .unwrap_or_else(|_| {
                log::warn!(
                    "{}: lang/ has more than {} keys; none is used",
                    package.display(),
                    translation_limits::MAX_KEYS
                );
                false
            })
    }

    /// Reads the package of a restarted plugin again; whether the interest changed.
    pub(crate) fn reload_package(&self, plugin: u32) -> bool {
        let path = self
            .packages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&plugin)
            .cloned();
        path.is_some_and(|p| self.load_package(plugin, &p))
    }

    /// A plugin was disabled, unloaded or restarted: its patterns go; whether the interest
    /// changed.
    pub(crate) fn forget_plugin(&self, plugin: u32) -> bool {
        let mut plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        let before = plugins.len();
        plugins.retain(|o| o.plugin != plugin);
        before != plugins.len() && self.publish(&plugins)
    }

    /// The locale a player's client reported.
    pub(crate) fn set_locale(&self, player: u128, locale: &str) {
        if let Some(locale) = locale_name(locale) {
            self.locales
                .write()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(player, locale);
        }
    }

    /// A player left.
    pub(crate) fn forget_player(&self, player: u128) {
        self.locales
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&player);
    }

    /// The locale of a player (`en_us` until its client reported one).
    pub(crate) fn locale(&self, player: u128) -> Box<str> {
        self.locales
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&player)
            .cloned()
            .unwrap_or_else(|| FALLBACK.into())
    }

    /// A clientbound play body for `player` with the plugins' patterns rendered; `None` when
    /// it stays as it is.
    pub(crate) fn apply(
        &self,
        protocol: &dyn PacketProtocol,
        player: u128,
        id: i32,
        body: &[u8],
    ) -> Option<Vec<u8>> {
        if !self.ids.contains(&id) {
            return None;
        }
        let catalog = self.catalog.load();
        if !catalog.hit(body) {
            return None;
        }
        let (state, direction) = (net::packet_state::PLAY, net::packet_direction::CLIENTBOUND);
        let mut value = protocol.decode_value(state, direction, body).ok()?;
        if !catalog.render(&mut value, &self.locale(player)) {
            return None;
        }
        protocol.encode_value(state, direction, id, &value).ok()
    }
}

impl crate::Inner {
    /// Reads a package's `lang/` folder for the plugin `local`, right before its `load`.
    pub(crate) fn translations_of_package(&self, local: u32, package: &Path) {
        if self.packets.translations.load_package(local, package) {
            self.packets.republish();
        }
    }

    /// Reads the package of a restarting plugin `local` again, right before its `load`.
    pub(crate) fn translations_of_restarted(&self, local: u32) {
        if self.packets.translations.reload_package(local) {
            self.packets.republish();
        }
    }
}

/// The `lang/*.json` files of a package: file name and bytes (files beyond
/// [`translation_limits::MAX_JSON`] are left out).
fn package_files(package: &Path) -> Vec<(String, Vec<u8>)> {
    let max = u64::from(translation_limits::MAX_JSON);
    let mut files = Vec::new();
    if package.is_dir() {
        let Ok(entries) = fs::read_dir(package.join(crate::loader::LANG)) else {
            return files;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let small = entry
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= max);
            if small
                && name.ends_with(".json")
                && let Ok(bytes) = fs::read(entry.path())
            {
                files.push((name, bytes));
            }
        }
    } else if let Some(mut zip) = fs::File::open(package)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok())
    {
        for i in 0..zip.len() {
            let Ok(file) = zip.by_index(i) else {
                continue;
            };
            let Some(name) = file.name().ok().and_then(|n| {
                n.strip_prefix("lang/")
                    .filter(|n| !n.contains('/') && n.ends_with(".json"))
                    .map(str::to_owned)
            }) else {
                continue;
            };
            let mut bytes = Vec::new();
            if file.size() <= max && file.take(max).read_to_end(&mut bytes).is_ok() {
                files.push((name, bytes));
            }
        }
    }
    files.sort();
    files
}

#[cfg(test)]
#[path = "translations_tests.rs"]
mod tests;
