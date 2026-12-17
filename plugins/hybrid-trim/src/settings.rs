//! The plugin's `config.toml`. An environment variable `HYBRID_TRIM__<KEY>`
//! (`HYBRID_TRIM__KEEP_DAYS`; hosting panels set them, as for the server's `trim.*` settings
//! before) wins over the key of `config.toml`.

use hybrid_plugin::Config;

/// The configured rules of trims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrimConfig {
    /// Chunks players spent more seconds near are kept.
    pub(crate) max_inhabited_seconds: u32,
    /// Chunks kept around places of players.
    pub(crate) protect_radius: u32,
    /// Chunks kept around the world spawn.
    pub(crate) spawn_radius: u32,
    /// Days a finished trim stays in the undo store; 0 = until `purge`.
    pub(crate) keep_days: u32,
    /// A named backup before a world's first trim when backups are set up.
    pub(crate) backup_first: bool,
}

impl Default for TrimConfig {
    fn default() -> TrimConfig {
        TrimConfig {
            max_inhabited_seconds: 10,
            protect_radius: 4,
            spawn_radius: 16,
            keep_days: 14,
            backup_first: true,
        }
    }
}

/// The environment variable of a key (`keep-days`: `HYBRID_TRIM__KEEP_DAYS`).
fn env(key: &str) -> Option<String> {
    let name = format!(
        "HYBRID_TRIM__{}",
        key.to_ascii_uppercase().replace('-', "_")
    );
    std::env::var(name).ok().map(|v| v.trim().to_owned())
}

/// A whole number of the configuration within `0..=max`, else `default` (with a warning).
fn int(config: Config, key: &str, max: u32, default: u32) -> u32 {
    let value = match env(key) {
        Some(v) => v.parse::<i64>().map_err(|_| ()),
        None => config.int(key).map_err(|_| ()),
    };
    match value {
        Ok(v) if (0..=i64::from(max)).contains(&v) => u32::try_from(v).unwrap_or(default),
        Ok(v) => {
            hybrid_plugin::warn!("{key} = {v} is not within 0 to {max}, using {default}");
            default
        }
        Err(()) => default,
    }
}

/// The configuration of `config.toml` and the environment.
pub(crate) fn resolve(config: Config) -> TrimConfig {
    let d = TrimConfig::default();
    let backup_first = match env("backup-first").as_deref() {
        Some("true") => true,
        Some("false") => false,
        _ => config.bool_or("backup-first", d.backup_first),
    };
    TrimConfig {
        max_inhabited_seconds: int(
            config,
            "max-inhabited-seconds",
            3600,
            d.max_inhabited_seconds,
        ),
        protect_radius: int(config, "protect-radius", 32, d.protect_radius),
        spawn_radius: int(config, "spawn-radius", 64, d.spawn_radius),
        keep_days: int(config, "keep-days", 3650, d.keep_days),
        backup_first,
    }
}
