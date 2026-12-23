//! Resource packs per Minecraft version, chosen by the server owner ([`FILE`]): clients of a
//! version with an entry get its pack, or none, instead of the one of `server.properties`.

use std::sync::{Arc, PoisonError, RwLock};

use hybrid_multiversion::SUPPORTED;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Uuid;

use crate::ResourcePackInfo;

/// The file of the packs per version, next to `hybrid.toml`.
pub const FILE: &str = "multiversion-resource-packs.toml";

/// Login plugin channel on which a server asks a Hybrid proxy for the client's own version:
/// the proxy translates older clients itself, so the server only sees the current one. The
/// answer is the protocol number (`VarInt`), 0 for a Bedrock player; everyone else answers
/// without payload. Only asked while there are packs per version.
pub const CLIENT_VERSION_CHANNEL: &str = "hybrid:client_version";

/// Longest URL the packet holds.
const MAX_URL: usize = 32767;

/// The packs per version in effect, shared by the server's connections: [`Self::load`]
/// replaces them (at the start and on a reload), players who join later get the new ones.
#[derive(Debug, Clone, Default)]
pub struct ResourcePacks(Arc<RwLock<Vec<Entry>>>);

/// The pack of a client protocol; `None`: no pack.
type Entry = (i32, Option<ResourcePackInfo>);

impl ResourcePacks {
    /// Reads the file's text and uses its entries from now on; `required` and `prompt` are
    /// those of `server.properties`. Returns one warning per entry that needs attention.
    pub fn load(&self, text: &str, required: bool, prompt: Option<&Component>) -> Vec<String> {
        let mut warnings = Vec::new();
        self.set(parse(text, required, prompt, &mut warnings));
        warnings
    }

    /// Back to the pack of `server.properties` for everyone (the file is gone).
    pub fn clear(&self) {
        self.set(Vec::new());
    }

    fn set(&self, entries: Vec<Entry>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = entries;
    }

    /// Whether no version has an entry.
    pub(crate) fn is_empty(&self) -> bool {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    /// The pack for clients of `protocol`, `normal` without an entry.
    pub(crate) fn pack(
        &self,
        protocol: i32,
        normal: Option<&ResourcePackInfo>,
    ) -> Option<ResourcePackInfo> {
        let entries = self.0.read().unwrap_or_else(PoisonError::into_inner);
        match entries.iter().find(|(p, _)| *p == protocol) {
            Some((_, pack)) => pack.clone(),
            None => normal.cloned(),
        }
    }
}

/// The releases of the protocol of release `name`, and that protocol.
fn version(name: &str) -> Option<(i32, &'static [&'static str])> {
    std::iter::once(current())
        .chain(SUPPORTED.iter().map(|v| (v.protocol, v.names)))
        .find(|(_, names)| names.contains(&name))
}

/// The server's own version.
fn current() -> (i32, &'static [&'static str]) {
    (
        hybrid_protocol::PROTOCOL_VERSION,
        &[hybrid_protocol::VERSION_ID],
    )
}

fn parse(
    text: &str,
    required: bool,
    prompt: Option<&Component>,
    warnings: &mut Vec<String>,
) -> Vec<Entry> {
    let table: toml::Table = match text.parse() {
        Ok(table) => table,
        Err(e) => {
            warnings.push(format!(
                "{FILE} is no valid TOML, every player gets the normal resource pack: {}",
                e.to_string().trim()
            ));
            return Vec::new();
        }
    };
    let mut out: Vec<Entry> = Vec::new();
    for (name, value) in &table {
        let Some((protocol, names)) = version(name) else {
            let supported: Vec<_> = std::iter::once(current().1)
                .chain(SUPPORTED.iter().map(|v| v.names))
                .flatten()
                .copied()
                .collect();
            warnings.push(format!(
                "{FILE}: [\"{name}\"] is ignored, no supported version (write it in quotes, \
                 like [\"1.21.4\"]); supported: {}",
                supported.join(", ")
            ));
            continue;
        };
        let source = match entry(value) {
            Ok(source) => source,
            Err(e) => {
                warnings.push(format!(
                    "{FILE}: [\"{name}\"] is ignored, its players get the normal resource pack: {e}"
                ));
                continue;
            }
        };
        let pack = source.map(|(url, hash)| ResourcePackInfo {
            id: Uuid::from_name_bytes(url.as_bytes()),
            url,
            hash,
            required,
            prompt: prompt.cloned(),
        });
        if let Some((_, first)) = out.iter().find(|(p, _)| *p == protocol) {
            if *first != pack {
                warnings.push(format!(
                    "{FILE}: [\"{name}\"] is ignored: the server cannot tell {} apart, and \
                     another of them has an entry already",
                    names.join(" and ")
                ));
            }
            continue;
        }
        if pack.as_ref().is_some_and(|p| p.hash.is_empty()) {
            warnings.push(format!(
                "{FILE}: [\"{name}\"] has no sha1: players notice a changed pack only when its \
                 url changes"
            ));
        }
        out.push((protocol, pack));
    }
    out
}

/// One entry: the pack's URL and SHA-1 (empty without one), `None` for `send = false`.
fn entry(value: &toml::Value) -> Result<Option<(String, String)>, String> {
    let table = value
        .as_table()
        .ok_or("it must be a table with `url` and `sha1`, or `send = false`")?;
    if let Some(key) = table
        .keys()
        .find(|k| !matches!(k.as_str(), "url" | "sha1" | "send"))
    {
        return Err(format!(
            "unknown key `{key}` (only `url`, `sha1` and `send`)"
        ));
    }
    match table.get("send") {
        None | Some(toml::Value::Boolean(true)) => {}
        Some(toml::Value::Boolean(false)) => return Ok(None),
        Some(_) => return Err("`send` must be true or false".into()),
    }
    let text = |key: &str| match table.get(key) {
        None => Ok(""),
        Some(v) => v.as_str().ok_or(format!("`{key}` must be a text")),
    };
    let (url, sha1) = (text("url")?, text("sha1")?);
    if url.is_empty() {
        return Err("it needs the pack's `url`, or `send = false` for no pack".into());
    }
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    if host.is_none_or(|h| h.is_empty() || h.starts_with(['/', ':', '?', '#']))
        || url.contains(|c: char| c.is_whitespace() || c.is_control())
        || url.len() > MAX_URL
    {
        return Err(format!(
            "`{url}` is no web address starting with https:// or http://"
        ));
    }
    if !sha1.is_empty() && (sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(format!("`{sha1}` is no SHA-1 (40 characters, 0-9 and a-f)"));
    }
    Ok(Some((url.to_owned(), sha1.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA1: &str = "0123456789abcdef0123456789abcdef01234567";

    fn protocol(name: &str) -> i32 {
        version(name).unwrap().0
    }

    #[test]
    fn own_entry_fallback_and_excluded_version() {
        let packs = ResourcePacks::default();
        assert!(packs.is_empty());
        let text = format!(
            "[\"1.21.4\"]\nurl = \"https://example.com/old.zip\"\nsha1 = \"{SHA1}\"\n\
             [\"1.20.1\"]\nsend = false\n"
        );
        assert_eq!(packs.load(&text, true, None), [""; 0]);
        let normal = ResourcePackInfo {
            id: Uuid(1),
            url: "https://example.com/pack.zip".into(),
            hash: String::new(),
            required: true,
            prompt: None,
        };
        let old = packs.pack(protocol("1.21.4"), Some(&normal)).unwrap();
        assert_eq!(old.url, "https://example.com/old.zip");
        assert_eq!((old.hash.as_str(), old.required), (SHA1, true));
        assert_ne!(old.id, normal.id);
        // 1.20 and 1.20.1 share a protocol; a version without an entry gets the normal pack.
        assert_eq!(packs.pack(protocol("1.20"), Some(&normal)), None);
        assert_eq!(packs.pack(protocol("26.4"), Some(&normal)), Some(normal));
        packs.clear();
        assert!(packs.is_empty());
    }

    #[test]
    fn invalid_entries_are_named_and_skipped() {
        for (entry, named) in [
            ("[\"1.8\"]\nsend = false", "[\"1.8\"]"),
            ("[1.21.4]\nsend = false", "write it in quotes"),
            ("[\"1.21.4\"]\nurl = \"example.com/a.zip\"", "[\"1.21.4\"]"),
            (
                "[\"1.21.4\"]\nurl = \"https://example.com/a.zip\"\nsha1 = \"abc\"",
                "[\"1.21.4\"]",
            ),
            ("[\"1.21.4\"]\nsha = \"abc\"", "`sha`"),
            ("[\"1.21.4\"", "no valid TOML"),
        ] {
            let packs = ResourcePacks::default();
            let warnings = packs.load(entry, false, None);
            let [warning] = warnings.as_slice() else {
                panic!("{entry}: {warnings:?}");
            };
            assert!(warning.contains(named), "{entry}: {warning}");
            assert!(packs.is_empty(), "{entry}");
        }
    }
}
