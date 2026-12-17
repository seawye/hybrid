//! Pack files as Vanilla's resource managers see them: which file names are resources
//! (`Identifier.tryBuild` while listing) and how their text is read (`Resource.openAsReader`).

use std::io::Read;
use std::path::Path;

/// `Identifier.isValidNamespace`.
pub fn valid_namespace(namespace: &str) -> bool {
    namespace != ".."
        && namespace
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.'))
}

/// `Identifier.isValidPath`.
pub fn valid_path(path: &str) -> bool {
    path.bytes()
        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.' | b'/'))
}

/// Whether `namespace:path` (the path relative to the namespace folder, with its directory
/// and extension) is a resource; if not, it is logged and skipped like Vanilla does.
pub fn listable(namespace: &str, path: &str) -> bool {
    if valid_namespace(namespace) && valid_path(path) {
        return true;
    }
    log::warn!("Invalid path in datapack: {namespace}:{path}, ignoring");
    false
}

/// `Resource.openAsReader`: the file as UTF-8 text where malformed bytes become U+FFFD, as
/// Java's decoder does; a file saved in another encoding still loads.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    Ok(decode(crate::files::read(path)?))
}

/// [`read_text`] of at most `limit` bytes of `reader`.
pub fn read_text_from(reader: impl Read, limit: u64) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    reader.take(limit).read_to_end(&mut bytes)?;
    Ok(decode(bytes))
}

fn decode(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}

/// `BufferedReader.lines`: lines end at `\n`, `\r` or `\r\n`.
pub fn lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(end) = rest.find(['\n', '\r']) {
        out.push(rest.get(..end).unwrap_or(""));
        let skip = if rest.get(end..end.saturating_add(2)) == Some("\r\n") {
            2
        } else {
            1
        };
        rest = rest.get(end.saturating_add(skip)..).unwrap_or("");
    }
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

/// `String.trim`: strips the characters up to U+0020 at both ends, nothing else.
pub fn java_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c <= ' ')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_like_vanilla() {
        assert_eq!(
            decode(b"say caf\xe9 \xa7a".to_vec()),
            "say caf\u{fffd} \u{fffd}a"
        );
        assert_eq!(lines("a\r\nb\rc\n\nd"), ["a", "b", "c", "", "d"]);
        assert_eq!(lines("a\n"), ["a"]);
        assert_eq!(java_trim("\u{1}\t say x\u{a0}\r"), "say x\u{a0}");
        assert!(valid_path("function/a/b-c_d.e.mcfunction"));
        assert!(!valid_path("function/A.mcfunction"));
        assert!(!valid_path("function/a b.mcfunction"));
        assert!(!valid_namespace(".."));
        assert!(!valid_namespace("a/b"));
    }
}
