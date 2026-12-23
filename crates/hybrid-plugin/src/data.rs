//! The plugin's config, data folder, registries and tags, services of other plugins.

use std::path::PathBuf;

use hybrid_abi as abi;

use crate::error::{ErrorCode, Result};
use crate::key::Key;
use crate::raw;

/// The plugin's `config.toml` ([`Load::config`](crate::Load::config)); keys are dotted paths
/// (`menu.title`).
#[derive(Clone, Copy, Debug)]
pub struct Config(());

impl Config {
    pub(crate) fn new() -> Config {
        Config(())
    }

    /// A string.
    pub fn string(&self, key: &str) -> Result<String> {
        raw::data::config_string(key)
    }

    /// A string, or `default` when it is missing.
    pub fn string_or(&self, key: &str, default: &str) -> String {
        self.string(key).unwrap_or_else(|_| default.to_owned())
    }

    /// An integer.
    pub fn int(&self, key: &str) -> Result<i64> {
        raw::data::config_int(key)
    }

    /// A number.
    pub fn float(&self, key: &str) -> Result<f64> {
        raw::data::config_float(key)
    }

    /// A boolean.
    pub fn bool(&self, key: &str) -> Result<bool> {
        raw::data::config_bool(key)
    }

    /// A boolean, or `default` when it is missing.
    pub fn bool_or(&self, key: &str, default: bool) -> bool {
        self.bool(key).unwrap_or(default)
    }

    /// A text with markup ([`Text::mini`](crate::Text::mini)).
    pub fn text(&self, key: &str) -> Result<crate::Text> {
        self.string(key).map(|s| crate::Text::mini(&s))
    }

    /// Any value as TOML text (tables, arrays).
    pub fn toml(&self, key: &str) -> Result<String> {
        raw::data::config_toml(key)
    }

    /// Sets a value from TOML text (`"\"text\""`, `"3"`, `"[1, 2]"`).
    pub fn set(&self, key: &str, toml: &str) -> Result<()> {
        raw::data::config_set(key, toml)
    }

    /// Writes the config back to `config.toml`.
    pub fn save(&self) -> Result<()> {
        raw::data::config_save()
    }
}

/// The plugin's data folder (`plugins/<id>/`).
pub fn data_dir() -> Result<PathBuf> {
    raw::lifecycle::data_dir().map(PathBuf::from)
}

/// The value of a `hybrid.toml` rule as TOML text, e.g. `chat.max-pending-messages`
/// (settings of `server.properties` are none).
pub fn server_rule(name: &str) -> Result<String> {
    raw::data::server_rule(name)
}

/// The entries of a registry (`minecraft:item`).
pub fn registry_entries(registry: &str) -> Result<Vec<String>> {
    raw::strings(|out| raw::data::registry_entries(registry, out))
}

/// One entry of a data-driven registry as JSON.
pub fn registry_entry(registry: &str, entry: &str) -> Result<String> {
    raw::data::registry_entry(registry, entry)
}

/// The tags of a registry.
pub fn registry_tags(registry: &str) -> Result<Vec<String>> {
    raw::strings(|out| raw::data::registry_tags(registry, out))
}

/// The entries of a tag (`minecraft:logs` of `minecraft:block`).
pub fn tag_entries(registry: &str, tag: &str) -> Result<Vec<String>> {
    raw::strings(|out| raw::data::tag_entries(registry, tag, out))
}

/// Whether an entry is in a tag.
pub fn in_tag(registry: &str, tag: &str, entry: Key) -> Result<bool> {
    let name = entry.name()?;
    Ok(tag_entries(registry, tag)?.contains(&name))
}

/// Facts about a block type.
pub fn block_type(block: Key) -> Result<abi::data::BlockTypeInfo> {
    raw::data::block_type(block.raw())
}

/// Facts about an item type.
pub fn item_type(item: Key) -> Result<abi::data::ItemTypeInfo> {
    raw::data::item_type(item.raw())
}

/// The loaded plugins: (id, version).
pub fn plugins() -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    raw::lifecycle::plugins(&mut |e: &abi::lifecycle::PluginEntry| {
        // SAFETY: the host's strings are valid during the push.
        let (id, version) = unsafe { (crate::text::str(e.id), crate::text::str(e.version)) };
        out.push((id.to_owned(), version.to_owned()));
    })?;
    Ok(out)
}

/// Offers a service to other plugins: a `repr(C)` table that must live as long as the
/// process (a `static`), versioned by its provider.
pub fn provide_service(name: &str, version: u32, table: &'static impl Sync) -> Result<()> {
    // SAFETY: the table is a `static`: it lives as long as the process.
    let table = unsafe { raw::RawPtr::new(std::ptr::from_ref(table).cast()) };
    raw::lifecycle::provide_service(name, version, table)
}

/// Withdraws a service this plugin offered.
pub fn withdraw_service(name: &str) -> Result<()> {
    raw::lifecycle::withdraw_service(name)
}

/// Holds an empty server awake (`performance.sleep`) while `awake` is true: for work in
/// progress that a sleep would interrupt, such as a running job of a `sleep-safe` plugin.
/// Ends when the plugin is disabled. A server older than `hybrid.lifecycle` 1.1 answers
/// [`ErrorCode::Unsupported`](crate::ErrorCode).
pub fn keep_awake(awake: bool) -> Result<()> {
    raw::lifecycle::keep_awake(awake)
}

/// The table of a service another plugin offers, with its version; `None` without one.
///
/// # Safety
///
/// `T` must be the `repr(C)` table type the provider documents for that version.
pub unsafe fn find_service<T>(name: &str) -> Result<Option<(&'static T, u32)>> {
    match raw::lifecycle::find_service(name) {
        // SAFETY: guaranteed by the caller; provided tables live as long as the process.
        Ok(info) => Ok(unsafe { info.table.cast::<T>().as_ref() }.map(|t| (t, info.version))),
        Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
