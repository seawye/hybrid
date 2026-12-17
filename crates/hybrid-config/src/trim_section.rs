//! Trimming barely visited chunks became the plugin [`TRIM_PLUGIN`]: a `[trim]` section of
//! `hybrid.toml` moves once into the plugin's `config.toml` and leaves the file.

use std::io;
use std::path::Path;

use hybrid_platform::fs;

use crate::{HYBRID_FILE, edit, write_private};

/// The id of the trim plugin, which took over the `[trim]` section.
pub const TRIM_PLUGIN: &str = "hybrid-trim";

/// Moves a `[trim]` section of the file at `path` into `plugins/hybrid-trim/config.toml`
/// of the server folder `dir` when that does not exist yet, then removes it from the file,
/// with one line in the log. Returns the text (unchanged if it does not parse, has no
/// `[trim]` or the move fails, with a warning then: the section stays until a later start).
pub(crate) fn move_to_plugin(dir: &Path, path: &Path, text: String) -> String {
    let Ok(table) = text.parse::<toml::Table>() else {
        return text;
    };
    let Some(trim) = table.get("trim").and_then(toml::Value::as_table) else {
        return text;
    };
    let folder = dir.join("plugins").join(TRIM_PLUGIN);
    let target = folder.join("config.toml");
    let mut moved = String::new();
    if !trim.is_empty() && !target.exists() {
        let written = toml::to_string(trim)
            .map_err(|e| io::Error::other(e.to_string()))
            .and_then(|body| {
                fs::create_dir_all(&folder)?;
                write_private(&target, body)
            });
        if let Err(e) = written {
            log::warn!(
                "{HYBRID_FILE}: cannot move [trim] to {} ({e}); it stays here",
                target.display()
            );
            return text;
        }
        moved = format!(", its settings to plugins/{TRIM_PLUGIN}/config.toml");
    }
    match edit::drop_in_text(&text, &["trim".to_owned()]) {
        Ok(Some(edited)) => match write_private(path, &edited) {
            Ok(()) => {
                log::info!(
                    "{HYBRID_FILE}: removed [trim]{moved}: trimming barely visited chunks is \
                     the plugin {TRIM_PLUGIN} now; put its package into plugins/ to use it \
                     (docs/worlds.md)"
                );
                edited
            }
            Err(e) => {
                log::warn!("{HYBRID_FILE} cannot be written ({e}): it keeps [trim]");
                text
            }
        },
        Ok(None) => text,
        Err(e) => {
            log::warn!("{HYBRID_FILE}: cannot remove [trim] ({e})");
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_section_moves_into_the_plugin_once() {
        let dir = std::env::temp_dir().join(format!("hybrid-trim-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(HYBRID_FILE);
        let text = "profile = \"vanilla\"\n\n[trim]\nkeep-days = 3\nbackup-first = false\n";
        std::fs::write(&path, text).unwrap();
        let left = move_to_plugin(&dir, &path, text.to_owned());
        assert!(!left.contains("[trim]"), "{left}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), left);
        let config = dir.join("plugins").join(TRIM_PLUGIN).join("config.toml");
        let moved: toml::Table = std::fs::read_to_string(&config).unwrap().parse().unwrap();
        assert_eq!(moved["keep-days"].as_integer(), Some(3));
        assert_eq!(moved["backup-first"].as_bool(), Some(false));
        // The plugin's own config wins over a section set again later.
        let again = "[trim]\nkeep-days = 9\n";
        std::fs::write(&path, again).unwrap();
        assert!(!move_to_plugin(&dir, &path, again.to_owned()).contains("[trim]"));
        let kept: toml::Table = std::fs::read_to_string(&config).unwrap().parse().unwrap();
        assert_eq!(kept["keep-days"].as_integer(), Some(3));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
