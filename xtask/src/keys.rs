//! `cargo xtask keys`: writes the plugin SDK's Vanilla names (`crates/hybrid-keys/names.txt`)
//! from the pinned version's data: every registry's entries and built-in tags. A name the
//! version no longer has stays, marked removed (deprecated in the SDK) until the next major
//! version of the plugin ABI. `cargo xtask version update` runs it; the data goldens test that
//! the file is current.

use std::path::Path;

use hybrid_datagen::codegen::names::{Names, keys_file};

use crate::Result;

/// The list, relative to the repository root.
pub const NAMES_TXT: &str = "crates/hybrid-keys/names.txt";

/// `cargo xtask keys`: the list for the pinned version.
pub fn run(root: &Path) -> Result<()> {
    let data = crate::cache::current(root)?;
    if regen(root, &data)? {
        println!("keys: rewrote {NAMES_TXT}");
    } else {
        println!("keys: up to date");
    }
    Ok(())
}

/// Rewrites `<root>/NAMES_TXT` from the normalised data in `data`; `true` if it changed.
pub fn regen(root: &Path, data: &Path) -> Result<bool> {
    let version = std::fs::read_to_string(data.join("version.toml"))
        .map_err(|e| format!("{}: {e}", data.join("version.toml").display()))?;
    let version = version
        .lines()
        .find_map(|l| l.strip_prefix("id = "))
        .map(|v| v.trim_matches('"').to_owned())
        .ok_or("version.toml: no id")?;
    let path = root.join(NAMES_TXT);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let new = keys_file(&Names::read(data)?, &version, &old)?;
    if new == old {
        return Ok(false);
    }
    std::fs::write(&path, new).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(true)
}
