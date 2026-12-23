//! `hybrid.data`: the host side of [`hybrid_abi::data`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::data::*;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

hybrid_abi::hybrid_data!(crate::api::generate::host_interface {
    global DataGlobal, read DataRead, write DataWrite, host DataHost;
});

use std::io::Write as _;
use std::path::Path;
use std::sync::PoisonError;

use hybrid_abi::status;

use crate::Plugin;
use crate::api::{Error, HostCall, Result, keys};

/// Largest plugin config read.
const MAX_CONFIG: u64 = 1024 * 1024;

impl Plugin {
    /// Loads `config.toml` of the plugin's data folder, written from `defaults` first when it
    /// does not exist.
    pub(crate) fn config_load(&self, defaults: &str) -> Result<()> {
        let path = self.data_dir.join("config.toml");
        let exists = if self.parent.is_some() {
            hybrid_platform::fs::symlink_metadata(&path).is_ok()
        } else {
            path.exists()
        };
        if !exists
            && !defaults.is_empty()
            && let Err(e) = self.config_write(&path, defaults)
        {
            log::error!("[{}] Cannot write {}: {e}", self.id(), path.display());
            return Err(Error::new(
                status::ERROR,
                format!("cannot write the config: {e}"),
            ));
        }
        match read_config(&path, self.parent.is_some()) {
            Ok(table) => {
                *self.config.lock().unwrap_or_else(PoisonError::into_inner) = Some(table);
                Ok(())
            }
            Err(e) => {
                log::error!("[{}] {}: {e}", self.id(), path.display());
                Err(Error::invalid(format!("the config is invalid: {e}")))
            }
        }
    }

    /// Converts the value of a dotted key of the loaded config with `f`.
    pub(crate) fn config_value<R>(
        &self,
        key: &str,
        f: impl FnOnce(&toml::Value) -> Result<R>,
    ) -> Result<R> {
        let config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
        let table = config
            .as_ref()
            .ok_or_else(|| Error::new(status::WRONG_PHASE, "the config is not loaded"))?;
        let mut parts = key.split('.');
        let first = parts.next().and_then(|k| table.get(k));
        match parts.try_fold(first, |v, k| Some(v.and_then(|v| v.get(k)))) {
            Some(Some(value)) => f(value),
            _ => Err(Error::not_found(format!("the config has no {key}"))),
        }
    }

    /// Sets a dotted key of the loaded config to a value given in TOML.
    pub(crate) fn config_set(&self, key: &str, value: &str) -> Result<()> {
        // A TOML value parses as the value of a one-key document.
        let value = format!("v = {value}")
            .parse::<toml::Table>()
            .ok()
            .and_then(|mut doc| doc.remove("v"))
            .ok_or_else(|| Error::invalid("the value is no TOML value"))?;
        let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
        let table = config
            .as_mut()
            .ok_or_else(|| Error::new(status::WRONG_PHASE, "the config is not loaded"))?;
        let parts: Vec<&str> = key.split('.').collect();
        let (last, path) = parts
            .split_last()
            .filter(|_| parts.iter().all(|p| !p.is_empty()))
            .ok_or_else(|| Error::invalid("invalid config key"))?;
        let mut at = table;
        for part in path {
            let entry = at
                .entry((*part).to_owned())
                .or_insert_with(|| toml::Value::Table(toml::Table::new()));
            let toml::Value::Table(next) = entry else {
                return Err(Error::invalid(format!("{part} is no table")));
            };
            at = next;
        }
        at.insert((*last).to_owned(), value);
        Ok(())
    }

    /// Writes a config file. A child plugin writes to its folder itself: there a new file
    /// takes the place of whatever has the name, so a link is not followed.
    fn config_write(&self, path: &Path, text: &str) -> std::io::Result<()> {
        use hybrid_platform::fs;
        if self.parent.is_none() {
            return fs::write(path, text);
        }
        let new = path.with_extension("toml.new");
        let _ = fs::remove_file(&new);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&new)?;
        file.write_all(text.as_bytes())?;
        drop(file);
        fs::rename(&new, path)
    }

    /// Writes the loaded config to `config.toml`.
    pub(crate) fn config_save(&self) -> Result<()> {
        let text = {
            let config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            let table = config
                .as_ref()
                .ok_or_else(|| Error::new(status::WRONG_PHASE, "the config is not loaded"))?;
            toml::to_string_pretty(table).map_err(|e| Error::new(status::ERROR, e.to_string()))?
        };
        let path = self.data_dir.join("config.toml");
        self.config_write(&path, &text).map_err(|e| {
            log::error!("[{}] Cannot write {}: {e}", self.id(), path.display());
            Error::new(status::ERROR, format!("cannot write the config: {e}"))
        })
    }
}

/// Reads a config; `plain`: only a file that is no link.
fn read_config(path: &Path, plain: bool) -> std::result::Result<toml::Table, String> {
    use std::io::Read as _;
    let file = if plain {
        hybrid_platform::fs::open_plain(path)
    } else {
        hybrid_platform::fs::File::open(path)
    };
    let file = match file {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(toml::Table::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut text = String::new();
    file.take(MAX_CONFIG)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    text.parse().map_err(|e: toml::de::Error| e.to_string())
}

/// The error of a config value of another type.
fn wrong_type(key: &str, ty: &str) -> Error {
    Error::invalid(format!("{key} is no {ty}"))
}

/// A config value as TOML text (a table without its header).
pub(crate) fn toml_text(value: &toml::Value) -> Result<String> {
    match value {
        toml::Value::Table(t) => {
            toml::to_string(t).map_err(|e| Error::new(status::ERROR, e.to_string()))
        }
        v => Ok(v.to_string()),
    }
}

/// A config value as a float (integers convert).
pub(crate) fn float_value(key: &str, value: &toml::Value) -> Result<f64> {
    match value {
        toml::Value::Float(f) => Ok(*f),
        #[allow(
            clippy::cast_precision_loss,
            reason = "a config integer read as a float, as TOML readers do"
        )]
        toml::Value::Integer(i) => Ok(*i as f64),
        _ => Err(wrong_type(key, "number")),
    }
}

impl DataHost for HostCall<'_> {
    fn config_load(&self, defaults: &str) -> Result<()> {
        self.plugin.config_load(defaults)
    }

    fn config_string(&self, key: &str) -> Result<String> {
        self.plugin.config_value(key, |v| match v {
            toml::Value::String(s) => Ok(s.clone()),
            _ => Err(wrong_type(key, "string")),
        })
    }

    fn config_int(&self, key: &str) -> Result<i64> {
        self.plugin.config_value(key, |v| match v {
            toml::Value::Integer(i) => Ok(*i),
            _ => Err(wrong_type(key, "integer")),
        })
    }

    fn config_float(&self, key: &str) -> Result<f64> {
        self.plugin.config_value(key, |v| float_value(key, v))
    }

    fn config_bool(&self, key: &str) -> Result<bool> {
        self.plugin.config_value(key, |v| match v {
            toml::Value::Boolean(b) => Ok(*b),
            _ => Err(wrong_type(key, "boolean")),
        })
    }

    fn config_toml(&self, key: &str) -> Result<String> {
        self.plugin.config_value(key, toml_text)
    }

    fn config_set(&self, key: &str, toml: &str) -> Result<()> {
        self.plugin.config_set(key, toml)
    }

    fn config_save(&self) -> Result<()> {
        self.plugin.config_save()
    }

    fn key(&self, name: &str) -> Result<Key> {
        crate::quota::key(self.plugin, name)?;
        keys::intern(name)
    }

    fn key_name(&self, key: Key) -> Result<String> {
        keys::require(key).map(str::to_owned)
    }

    fn modify_registry(&self, spec: &RegistryModifierSpec) -> Result<()> {
        self.inner.add_registry_modifier(self.plugin, spec)
    }

    fn game(&self, out: &mut dyn FnMut(&GameInfo)) -> Result<()> {
        let settings = &self.inner.settings;
        out(&GameInfo {
            size: hybrid_abi::size_of::<GameInfo>(),
            data_version: settings.data_version,
            protocol: settings.game.protocol,
            minecraft: Str::new(&settings.game.minecraft),
            brand: Str::new(&settings.game.brand),
            version: Str::new(&settings.game.version),
        });
        Ok(())
    }
}
