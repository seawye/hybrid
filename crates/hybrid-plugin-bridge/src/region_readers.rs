//! Startup hint for Paper/Spigot plugins that read a world's Anvil region files (`.mca`)
//! from disk themselves (#843): on a world in the own format they find none. Nothing is
//! read unless the world is in the own format and `plugins/` holds Bukkit jars.

use std::io::Read as _;
use std::path::Path;

use hybrid_plugin_host::loader;
use hybrid_protocol::text::style;

/// Plugins (their `plugin.yml` name) that read region files themselves, and what goes
/// wrong for them on a world in the own format.
const REGION_READERS: &[(&str, &str)] = &[
    ("Pl3xMap", "its map stays empty"),
    ("BlueMap", "its map stays empty"),
    ("squaremap", "its full render finds no chunks"),
    ("dynmap", "its full render finds no saved chunks"),
    (
        "Chunky",
        "`/chunky trim` finds nothing to trim (the `hybrid-trim` plugin's `/trim` works on both formats)",
    ),
];

/// Largest `plugin.yml` read for its name.
const MAX_DESCRIPTION: u64 = 256 * 1024;

/// Warns once per installed plugin of [`REGION_READERS`]; call only when world `level` is
/// in the own format (`WorldFormat::Hybrid`). Worlds in Anvil (`.mca`, the default) run these
/// plugins—including `Chunky`—natively without calling this check.
pub fn warn_own_format(plugins: &Path, level: &str) {
    if !plugins.is_dir() {
        return;
    }
    for jar in loader::bukkit_jars(plugins) {
        let Some(name) = plugin_name(&jar) else {
            continue;
        };
        let Some((name, effect)) = REGION_READERS
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(&name))
        else {
            continue;
        };
        log::warn!(
            "{} reads Anvil region files (.mca) itself, but world \"{level}\" is in the \
             Hybrid format: {effect}. To use it, set {} and {} (converts the world at the \
             next start), or stop the server and run {}.",
            style::console(style::NAME, name),
            style::console(style::COMMAND, "storage.world-format = \"anvil\""),
            style::console(style::COMMAND, "storage.convert-world = true"),
            style::console(style::COMMAND, "hybrid convert --to anvil"),
        );
    }
}

/// The `name` of the jar's `plugin.yml` (or `paper-plugin.yml`).
fn plugin_name(jar: &Path) -> Option<String> {
    let mut zip = zip::ZipArchive::new(hybrid_platform::fs::File::open(jar).ok()?).ok()?;
    let mut text = String::new();
    for file in ["paper-plugin.yml", "plugin.yml"] {
        if let Ok(entry) = zip.by_name(file) {
            entry.take(MAX_DESCRIPTION).read_to_string(&mut text).ok()?;
            break;
        }
    }
    yaml_name(&text)
}

/// The top-level `name:` value of a plugin description.
fn yaml_name(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line.strip_prefix("name:")?.split(" #").next()?.trim();
        let value = value.trim_matches(|c| c == '"' || c == '\'');
        (!value.is_empty()).then(|| value.to_owned())
    })
}
