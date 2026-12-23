//! Configuration: rule catalogue, profiles, `server.properties` and `hybrid.toml` loading,
//! layering and reload.
//!
//! - `server.properties` holds Vanilla's keys only ([`ServerProperties`]).
//! - `hybrid.toml` holds everything Hybrid-specific: the `profile`, rule overrides,
//!   per-world sections `[worlds."minecraft:the_nether"]` and the extra worlds
//!   `[extra-worlds.<name>]` ([`ExtraWorld`]).
//! - Layers, lowest first: profile defaults → global keys → the world's section → environment
//!   variables `HYBRID_<KEY>` (dots become `__`, dashes `_`, e.g.
//!   `HYBRID_PERFORMANCE__TICK__PARALLEL_DIMENSIONS=false`; `HYBRID_PROFILE` selects the profile).
//!   An empty variable is ignored (for boolean and enumeration rules also `default`), so panels
//!   can leave a key at its profile or file value.
//! - The result is plain structs ([`ServerRules`], [`WorldRules`]); hot paths read fields.
//!   A reload builds a new [`Config`]; the server swaps it at a tick boundary.

#![forbid(unsafe_code)]

mod catalogue;
pub mod edit;
pub mod migrate;
mod overrides;
pub mod properties;
mod rule;
pub mod schedule;
mod trim_section;

pub use catalogue::*;
pub use overrides::{KEEP, Override, property_override};
pub use properties::{
    Difficulty, GameMode, PropertyInfo, PropertyKind, RegionFileCompression, ServerProperties,
};
pub use rule::{
    AntiXrayMode, AttackIndicator, AutoOr, BackupFormat, ColdChunks, DisabledOr, ExtraData,
    FullRingShape, GeneratorEngine, HardwareClass, HugePages, JournalCut, Kind, PluginRuntime,
    Profile, RedstoneImplementation, RuleInfo, RuleSet, RuleValue, StorageLayout, UpdateChannel,
    ValueShape, ValueType, VanillaOr, WorldFormat,
};
pub use toml;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{fmt, io};

use hybrid_platform::fs;

/// File name of the Vanilla properties.
pub const PROPERTIES_FILE: &str = "server.properties";
/// File name of the Hybrid configuration.
pub const HYBRID_FILE: &str = "hybrid.toml";
/// File name of the configuration before the project was renamed (#480): read when
/// [`HYBRID_FILE`] is missing and renamed to it on the first start.
pub const LEGACY_FILE: &str = "vanillite.toml";

/// The loaded configuration of a server.
#[derive(Clone, Debug)]
pub struct Config {
    /// Vanilla's `server.properties`.
    pub properties: ServerProperties,
    /// The selected profile.
    pub profile: Profile,
    /// Rules of server scope.
    pub server: ServerRules,
    /// World rules of worlds without their own section.
    world_defaults: WorldRules,
    /// World rules of worlds with a `[worlds."<dimension>"]` section.
    worlds: BTreeMap<String, WorldRules>,
    /// The extra worlds the server loads at startup (`[extra-worlds.<name>]`), by name.
    pub extra_worlds: Vec<ExtraWorld>,
    /// The scheduled tasks (`[schedule]`); shared, so that a reload shows as a new pointer.
    pub schedule: std::sync::Arc<schedule::Schedule>,
    /// Keys the operator set at the top level of the file or in an environment variable.
    explicit: BTreeSet<String>,
    /// Keys the operator set in a world's section, by dimension.
    explicit_worlds: BTreeMap<String, BTreeSet<String>>,
}

/// An extra world of `[extra-worlds.<name>]`: a world with its own folder `<name>/`, its own
/// `level.dat`, seed and generator, besides the default world (`level-name`), like a world of
/// Multiverse on Paper. Its dimension key is `minecraft:<name in lower case>`; its rules come
/// from `[worlds."minecraft:<name>"]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtraWorld {
    /// The folder and name, e.g. `lobby`.
    pub name: String,
    /// `environment`: `normal`, `nether` or `the_end` (its dimension type).
    pub environment: String,
    /// `generator`: `normal` (the environment's Vanilla terrain), `flat`, `void`,
    /// `amplified`, `large_biomes`, the key of a data pack dimension whose generator it
    /// takes, or a named plugin generator (`plugin:<name>[:<id>]`, `bukkit:<Plugin>[:<id>]`,
    /// see [`plugin_generator`]). Only used when the world is created.
    pub generator: String,
    /// `seed`: a number or a text like `level-seed`; empty for a random one. Only used when
    /// the world is created.
    pub seed: String,
    /// `generate-structures`. Only used when the world is created.
    pub generate_structures: bool,
}

impl ExtraWorld {
    /// The environments an extra world can have.
    pub const ENVIRONMENTS: [&str; 3] = ["normal", "nether", "the_end"];

    /// The generators an extra world can name besides a data pack dimension's key.
    pub const GENERATORS: [&str; 5] = ["normal", "flat", "void", "amplified", "large_biomes"];

    /// A world with the defaults: `normal`, Vanilla terrain, random seed, structures.
    pub fn new(name: &str) -> ExtraWorld {
        ExtraWorld {
            name: name.to_owned(),
            environment: "normal".to_owned(),
            generator: "normal".to_owned(),
            seed: String::new(),
            generate_structures: true,
        }
    }

    fn from_toml(name: &str, section: &toml::Table) -> Result<ExtraWorld, String> {
        let mut world = ExtraWorld::new(name);
        let text = |key: &str, value: &toml::Value| match value {
            toml::Value::String(s) => Ok(s.clone()),
            toml::Value::Integer(i) if key == "seed" => Ok(i.to_string()),
            other => Err(format!(
                "extra-worlds.{name}.{key}: expected a string, found {other}"
            )),
        };
        for (key, value) in section {
            match key.as_str() {
                "environment" => {
                    let env = text(key, value)?.to_ascii_lowercase();
                    if !Self::ENVIRONMENTS.contains(&env.as_str()) {
                        return Err(format!(
                            "extra-worlds.{name}.environment: {env:?} is none of normal, nether, the_end"
                        ));
                    }
                    world.environment = env;
                }
                "generator" => {
                    let generator = text(key, value)?;
                    if !Self::GENERATORS.contains(&generator.as_str()) && !generator.contains(':') {
                        return Err(format!(
                            "extra-worlds.{name}.generator: {generator:?} is none of {} and no \
                             dimension key",
                            Self::GENERATORS.join(", ")
                        ));
                    }
                    if let Some(Err(e)) = plugin_generator(&generator) {
                        return Err(format!("extra-worlds.{name}.generator: {e}"));
                    }
                    world.generator = generator;
                }
                "seed" => world.seed = text(key, value)?,
                "generate-structures" => {
                    world.generate_structures = value.as_bool().ok_or_else(|| {
                        format!("extra-worlds.{name}.generate-structures: expected a boolean")
                    })?;
                }
                other => {
                    log::warn!(
                        "{HYBRID_FILE}: unknown key {other:?} in extra-worlds.{name} is ignored"
                    );
                }
            }
        }
        Ok(world)
    }
}

/// The named plugin generator a `generator` value chooses: `plugin:<name>[:<id>]` gives
/// `(name, id)`, `bukkit:<Plugin>[:<id>]` the Open Bukkit Layer's generator `bukkit` with the id
/// `<Plugin>[:<id>]`. `None` for any other value (a world type or a dimension key); an error
/// for a malformed name.
pub fn plugin_generator(value: &str) -> Option<Result<(&str, &str), String>> {
    let valid = |name: &str| {
        !name.is_empty()
            && name.len() <= 64
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    };
    if let Some(rest) = value.strip_prefix("plugin:") {
        let (name, id) = rest.split_once(':').unwrap_or((rest, ""));
        return Some(if valid(name) {
            Ok((name, id))
        } else {
            Err(format!(
                "{value:?}: expected plugin:<name>[:<id>] with a name of letters, digits, _, - and ."
            ))
        });
    }
    let rest = value.strip_prefix("bukkit:")?;
    let plugin = rest.split_once(':').map_or(rest, |(p, _)| p);
    Some(if plugin.is_empty() {
        Err(format!("{value:?}: expected bukkit:<Plugin>[:<id>]"))
    } else {
        Ok(("bukkit", rest))
    })
}

/// Keys of removed features, with the reason: a `hybrid.toml` that still sets one (at the
/// top or in a world's section) loses it on the next start, with a note in the log.
const RETIRED_KEYS: &[(&str, &str)] = &[
    (
        "performance.region-threading.entity-lanes",
        "entity lanes were removed: a world's entities tick on the world's thread",
    ),
    (
        "debug.replay-library",
        "the in-game replay viewer was removed: session recordings replay with `cargo xtask parity replay`",
    ),
    (
        "maintenance",
        "maintenance mode was removed: a plugin can provide one",
    ),
    (
        "performance.chunks.warm-spawn",
        "the spawn area now loads on demand in every profile",
    ),
    ("backup.skip-forks", "forks of worlds were removed"),
];

/// Tables that were renamed, `(old, new)`. A `hybrid.toml` (at the top or in a world's
/// section) and the variables (`HYBRID_<OLD>__*`) may still use the old name: it is read as
/// the new one, and the file is rewritten to the new name on the next start, with a note in the
/// log. A key set under both names keeps the value under the new one.
const RENAMED_TABLES: &[(&str, &str)] = &[(
    // The mode only runs the chunk-tick phase (natural spawning, random ticks) per tile in
    // parallel; the world keeps one owning thread.
    "performance.region-threading",
    "performance.parallel-chunk-ticks",
)];

/// Moves the [`RENAMED_TABLES`] of a parsed `hybrid.toml` table (the top or a world's
/// section) to their new names.
fn rename_tables(table: &mut toml::Table) {
    for (old, new) in RENAMED_TABLES {
        let (Some((parent, old)), Some((_, new))) = (old.rsplit_once('.'), new.rsplit_once('.'))
        else {
            continue;
        };
        let parent = parent
            .split('.')
            .try_fold(&mut *table, |t, part| t.get_mut(part)?.as_table_mut());
        let Some(parent) = parent else { continue };
        let Some(value) = parent.remove(old) else {
            continue;
        };
        match (parent.get_mut(new), value) {
            (Some(toml::Value::Table(target)), toml::Value::Table(source)) => {
                for (key, value) in source {
                    target.entry(key).or_insert(value);
                }
            }
            (Some(_), _) => {}
            (None, value) => {
                parent.insert(new.to_owned(), value);
            }
        }
    }
}

/// The variable that set the rule `key` under the former name of its table
/// ([`RENAMED_TABLES`]); `None` for a rule outside a renamed table.
pub(crate) fn former_env_name(key: &str) -> Option<String> {
    RENAMED_TABLES.iter().find_map(|(old, new)| {
        let rest = key.strip_prefix(new)?.strip_prefix('.')?;
        Some(env_name(&format!("{old}.{rest}")))
    })
}

/// Rewrites the [`RENAMED_TABLES`] that `text` sets in the file at `path` to their new names;
/// returns the text (unchanged if it does not parse: loading reports that, and reads the old
/// names as the new ones).
fn rewrite_renamed_tables(path: &Path, mut text: String) -> String {
    let Ok(table) = text.parse::<toml::Table>() else {
        return text;
    };
    let worlds = table.get("worlds").and_then(toml::Value::as_table);
    let sections = std::iter::once(Vec::new()).chain(
        worlds
            .into_iter()
            .flatten()
            .filter(|(_, section)| section.is_table())
            .map(|(d, _)| vec!["worlds".to_owned(), d.clone()]),
    );
    let mut changed = false;
    for section in sections {
        for (old, new) in RENAMED_TABLES {
            let (Some((parent, old_name)), Some((_, new_name))) =
                (old.rsplit_once('.'), new.rsplit_once('.'))
            else {
                continue;
            };
            let mut parts = section.clone();
            parts.extend(parent.split('.').map(str::to_owned));
            let place = |name: &str| {
                section
                    .iter()
                    .map(String::as_str)
                    .chain([parent, name])
                    .collect::<Vec<_>>()
                    .join(".")
            };
            match edit::rename_in_text(&text, &parts, old_name, new_name) {
                Ok(Some(edited)) => {
                    text = edited;
                    changed = true;
                    log::info!(
                        "{HYBRID_FILE}: renamed [{}] to [{}] (same settings)",
                        place(old_name),
                        place(new_name)
                    );
                }
                Ok(None) => {}
                Err(e) => log::warn!(
                    "{HYBRID_FILE}: cannot rename [{}] to [{}] ({e}); it is read as the new name",
                    place(old_name),
                    place(new_name)
                ),
            }
        }
    }
    if changed && let Err(e) = write_private(path, &text) {
        log::warn!(
            "{HYBRID_FILE} cannot be written ({e}): it keeps the old table names, which are \
             read as the new ones"
        );
    }
    text
}

/// Removes the [`RETIRED_KEYS`] that `text` sets from the file at `path`; returns the text
/// without them (unchanged if it does not parse: loading reports that).
fn drop_retired_keys(path: &Path, mut text: String) -> String {
    let Ok(table) = text.parse::<toml::Table>() else {
        return text;
    };
    let worlds = table.get("worlds").and_then(toml::Value::as_table);
    let sections = std::iter::once(Vec::new()).chain(
        worlds
            .into_iter()
            .flatten()
            .filter(|(_, section)| section.is_table())
            .map(|(d, _)| vec!["worlds".to_owned(), d.clone()]),
    );
    let mut changed = false;
    for section in sections {
        for (key, why) in RETIRED_KEYS {
            let mut parts = section.clone();
            parts.extend(key.split('.').map(str::to_owned));
            match edit::drop_in_text(&text, &parts) {
                Ok(Some(edited)) => {
                    text = edited;
                    changed = true;
                    log::info!("{HYBRID_FILE}: removed {} ({why})", parts.join("."));
                }
                Ok(None) => {}
                Err(e) => log::warn!(
                    "{HYBRID_FILE}: cannot remove the retired key {} ({e})",
                    parts.join(".")
                ),
            }
        }
    }
    if changed && let Err(e) = write_private(path, &text) {
        log::warn!("{HYBRID_FILE} cannot be written ({e}): it keeps its retired keys");
    }
    text
}

/// The id of the voice chat plugin, which took over the built-in voice chat's `[voice]` section.
pub const VOICE_PLUGIN: &str = "hybrid-voice";

/// The voice chat became the plugin [`VOICE_PLUGIN`]: a `[voice]` section of the file at `path`
/// moves into the plugin's `config.toml` (`plugins/hybrid-voice/`) when that does not exist
/// yet, without `enabled` (the plugin runs when it is installed), and leaves the file, with one
/// line in the log. Returns the text (unchanged if it does not parse, has no `[voice]` or the
/// move fails, with a warning then).
fn move_voice_section(dir: &Path, path: &Path, text: String) -> String {
    let Ok(table) = text.parse::<toml::Table>() else {
        return text;
    };
    let Some(voice) = table.get("voice").and_then(toml::Value::as_table) else {
        return text;
    };
    let folder = dir.join("plugins").join(VOICE_PLUGIN);
    let target = folder.join("config.toml");
    let mut settings = voice.clone();
    settings.remove("enabled");
    let mut moved = String::new();
    if !settings.is_empty() && !target.exists() {
        let written = toml::to_string(&settings)
            .map_err(|e| io::Error::other(e.to_string()))
            .and_then(|body| {
                fs::create_dir_all(&folder)?;
                write_private(&target, body)
            });
        if let Err(e) = written {
            log::warn!(
                "{HYBRID_FILE}: cannot move [voice] to {} ({e}); it stays here",
                target.display()
            );
            return text;
        }
        moved = format!(", its settings to plugins/{VOICE_PLUGIN}/config.toml");
    }
    let edited = edit::drop_in_text(&text, &["voice".to_owned()]);
    match edited.map(|e| e.map(|e| write_private(path, &e).map(|()| e))) {
        Ok(Some(Ok(edited))) => {
            log::info!(
                "{HYBRID_FILE}: removed [voice]{moved}: the voice chat is the plugin \
                 {VOICE_PLUGIN} now; put its package into plugins/ to run it (docs/voice.md)"
            );
            edited
        }
        Ok(Some(Err(e))) => {
            log::warn!("{HYBRID_FILE} cannot be written ({e}): it keeps [voice]");
            text
        }
        Ok(None) => text,
        Err(e) => {
            log::warn!("{HYBRID_FILE}: cannot remove [voice] ({e})");
            text
        }
    }
}

/// A note in the log when the environment still sets the built-in voice chat's switch
/// (`HYBRID_VOICE__ENABLED`, a hosting panel's variable): the plugin [`VOICE_PLUGIN`] reads
/// its `HYBRID_VOICE__*` variables itself, the server none of them.
fn note_voice_variables() {
    if variable("HYBRID_VOICE__ENABLED").is_some() {
        log::info!(
            "HYBRID_VOICE__ENABLED is no server setting any more: the voice chat is the \
             plugin {VOICE_PLUGIN} now; put its package into plugins/ to run it (docs/voice.md)"
        );
    }
}

/// Rewrites a retired `profile` name ([`rule::RETIRED_PROFILES`]) in the file at `path` to the
/// profile that replaced it, with one line in the log; returns the text (unchanged if it does not
/// parse or sets no retired name: loading handles those).
fn migrate_retired_profile(path: &Path, text: String) -> String {
    let Ok(table) = text.parse::<toml::Table>() else {
        return text;
    };
    let Some(old) = table.get("profile").and_then(toml::Value::as_str) else {
        return text;
    };
    if Profile::parse(old).is_some() {
        return text;
    }
    let Some(profile) = Profile::retired(old) else {
        return text;
    };
    let edited = edit::KeyPath::parse("profile").and_then(|key| {
        edit::set_in_text(&text, &key, &toml::Value::String(profile.name().to_owned()))
    });
    match edited.map(|edited| write_private(path, &edited).map(|()| edited)) {
        Ok(Ok(edited)) => {
            log::info!(
                "{HYBRID_FILE}: the profile \"{old}\" is retired, rewrote it to \
                 \"{profile}\" (same behaviour)"
            );
            edited
        }
        Ok(Err(e)) => {
            log::warn!(
                "{HYBRID_FILE} cannot be written ({e}): profile \"{old}\" is read as \
                 \"{profile}\""
            );
            text
        }
        Err(e) => {
            log::warn!("{HYBRID_FILE}: cannot rewrite profile \"{old}\" ({e})");
            text
        }
    }
}

impl Config {
    /// Whether players' names belong to Minecraft accounts: checked by this server
    /// (`online-mode`) or by the proxy that forwards them (`proxy.online-mode`).
    pub fn players_have_accounts(&self) -> bool {
        let proxy = &self.server.proxy;
        let forwarding = proxy.bungeecord || !proxy.velocity_secret.is_empty();
        self.properties.online_mode || (forwarding && proxy.online_mode)
    }

    /// Loads both files from `dir`, writing `server.properties` back with all keys and creating
    /// a commented `hybrid.toml` if it is missing.
    pub fn load(dir: &Path) -> Result<Config, ConfigError> {
        Self::load_with(dir, true)
    }

    /// Loads both files from `dir` like [`Config::load`], but writes nothing (a look at the
    /// configuration before the server starts).
    pub fn peek(dir: &Path) -> Result<Config, ConfigError> {
        Self::load_with(dir, false)
    }

    fn load_with(dir: &Path, write: bool) -> Result<Config, ConfigError> {
        let toml_path = dir.join(HYBRID_FILE);
        let legacy_path = dir.join(LEGACY_FILE);
        let mut read_path = &toml_path;
        if !toml_path.exists() && legacy_path.exists() {
            if write {
                fs::rename(&legacy_path, &toml_path)
                    .map_err(|e| ConfigError::io(&legacy_path, &e))?;
                log::info!("Migrated the legacy config file to {HYBRID_FILE}");
            } else {
                read_path = &legacy_path;
            }
        }
        let existing = match fs::read_to_string(read_path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(ConfigError::io(read_path, &e)),
        };
        let migrating = existing.is_none() && migrate::is_bukkit_folder(dir);
        if migrating && write {
            backup_properties(dir)?;
        }
        let properties = load_properties(&dir.join(PROPERTIES_FILE), write)?;
        let text = if let Some(text) = existing {
            text
        } else {
            let migration = migrating
                .then(|| migrate::migrate(dir, &properties))
                .flatten();
            let text = migration
                .as_ref()
                .map_or_else(default_hybrid_toml, |m| m.toml.clone());
            if write {
                write_private(&toml_path, &text).map_err(|e| ConfigError::io(&toml_path, &e))?;
                for line in migration.iter().flat_map(|m| &m.log) {
                    log::info!("{line}");
                }
            }
            text
        };
        let text = if write {
            let text = move_voice_section(dir, &toml_path, text);
            note_voice_variables();
            let text = drop_retired_keys(&toml_path, text);
            let text = rewrite_renamed_tables(&toml_path, text);
            let text = trim_section::move_to_plugin(dir, &toml_path, text);
            migrate_retired_profile(&toml_path, text)
        } else {
            text
        };
        let mut table: toml::Table = text.parse().map_err(|e: toml::de::Error| ConfigError {
            path: toml_path.clone(),
            message: e.to_string(),
        })?;
        if !table.contains_key("profile") {
            // Written before a non-Vanilla default existed (#319): the server keeps Vanilla.
            table.insert(
                "profile".to_owned(),
                toml::Value::String("vanilla".to_owned()),
            );
            if write {
                Self::pin_vanilla(&toml_path, &text);
            }
        }
        if write {
            let secrets: Vec<&str> = ServerRules::RULES
                .iter()
                .filter(|r| r.secret)
                .filter(|r| {
                    r.key
                        .split('.')
                        .try_fold(&table, |t, k| match t.get(k) {
                            Some(toml::Value::Table(t)) => Some(t),
                            Some(toml::Value::String(s)) if !s.is_empty() => Some(t),
                            _ => None,
                        })
                        .is_some()
                })
                .map(|r| r.key)
                .collect();
            if !secrets.is_empty() {
                warn_if_world_readable(&toml_path, &secrets.join(", "));
            }
            if !properties.rcon_password.is_empty() {
                warn_if_world_readable(&dir.join(PROPERTIES_FILE), "rcon.password");
            }
        }
        Self::from_parts(properties, table, &EnvOverrides::from_process()).map_err(|message| {
            ConfigError {
                path: toml_path,
                message,
            }
        })
    }

    /// Writes `profile = "vanilla"` into a `hybrid.toml` that sets no profile.
    fn pin_vanilla(path: &Path, text: &str) {
        match fs::write(path, with_vanilla_profile(text)) {
            Ok(()) => log::info!(
                "{HYBRID_FILE} sets no profile: wrote profile = \"vanilla\" into it, so \
                     this server keeps its Vanilla behaviour (new servers default to \"balanced\")"
            ),
            Err(e) => log::warn!(
                "{HYBRID_FILE} sets no profile and cannot be written ({e}): using \
                     \"vanilla\" for this run (new servers default to \"balanced\")"
            ),
        }
    }

    /// The profile `name` selects. A retired name ([`rule::RETIRED_PROFILES`]) selects the
    /// profile that replaced it, with a warning when it comes from `HYBRID_PROFILE` (the
    /// file's is rewritten on start, see [`migrate_retired_profile`]).
    fn profile_named(name: &str, from_env: bool) -> Result<Profile, String> {
        if let Some(profile) = Profile::parse(name) {
            return Ok(profile);
        }
        let profile = Profile::retired(name).ok_or_else(|| {
            let names: Vec<&str> = Profile::ALL.iter().map(|p| p.name()).collect();
            format!("unknown profile {name:?} ({})", names.join(", "))
        })?;
        if from_env {
            log::warn!(
                "HYBRID_PROFILE={name} is a retired profile name: using \"{profile}\"; set \
                 HYBRID_PROFILE={profile}"
            );
        }
        Ok(profile)
    }

    /// Builds the configuration from parsed parts. Unknown keys are logged as warnings;
    /// invalid values are errors. Variables that replace a different value of the file are
    /// logged (see [`Override`]).
    pub fn from_parts(
        properties: ServerProperties,
        table: toml::Table,
        env: &EnvOverrides,
    ) -> Result<Config, String> {
        let (config, overrides) = Self::build(properties, table, env)?;
        for o in &overrides {
            o.log();
        }
        Ok(config)
    }

    /// [`Config::from_parts`] without logging: the configuration and the file values that
    /// variables replace.
    fn build(
        properties: ServerProperties,
        mut table: toml::Table,
        env: &EnvOverrides,
    ) -> Result<(Config, Vec<Override>), String> {
        // The file's `profile` is always taken out of the table, so it is never reported as an
        // unknown key; `HYBRID_PROFILE` wins over it.
        let file_profile = table.remove("profile");
        let mut overrides: Vec<Override> = overrides::profile_override(
            env.profile.as_deref(),
            file_profile.as_ref().and_then(toml::Value::as_str),
        )
        .into_iter()
        .collect();
        let profile_name = match env.profile.as_deref() {
            Some(name) => Some(name.to_owned()),
            None => match file_profile {
                Some(toml::Value::String(name)) => Some(name),
                Some(other) => return Err(format!("profile: expected a string, found {other}")),
                None => None,
            },
        };
        let profile = match profile_name {
            Some(name) => Self::profile_named(&name, env.profile.is_some())?,
            None => Profile::default(),
        };
        let extra_worlds = match table.remove("extra-worlds") {
            Some(toml::Value::Table(worlds)) => worlds
                .iter()
                .map(|(name, section)| match section {
                    toml::Value::Table(section) => ExtraWorld::from_toml(name, section),
                    _ => Err(format!("extra-worlds.{name:?}: expected a table")),
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(other) => return Err(format!("extra-worlds: expected a table, found {other}")),
            None => Vec::new(),
        };
        let schedule =
            std::sync::Arc::new(schedule::Schedule::from_toml(table.remove("schedule"))?);
        rename_tables(&mut table);
        let world_sections = match table.remove("worlds") {
            Some(toml::Value::Table(worlds)) => {
                // `worlds.separate-values` and the like are server rules beside the sections.
                let (sections, keys): (toml::Table, toml::Table) = worlds
                    .into_iter()
                    .partition(|(key, value)| value.is_table() || !is_worlds_rule(key));
                if !keys.is_empty() {
                    table.insert("worlds".to_owned(), toml::Value::Table(keys));
                }
                sections
            }
            Some(other) => return Err(format!("worlds: expected a table, found {other}")),
            None => toml::Table::new(),
        };

        let mut server = ServerRules::for_profile(profile);
        let mut world_defaults = WorldRules::for_profile(profile);
        let mut explicit = BTreeSet::new();
        for (key, value) in flatten(&table) {
            let known = set_rule(&mut server, &key, value).map_err(|e| format!("{key}: {e}"))?
                | set_rule(&mut world_defaults, &key, value).map_err(|e| format!("{key}: {e}"))?;
            if known {
                explicit.extend(rule_keys(&key));
            } else if !key.starts_with("voice.") {
                // `[voice]` moves to the voice chat plugin on start ([`move_voice_section`]);
                // a look at the file before that (`Config::peek`) does not call it unknown.
                log::warn!("{HYBRID_FILE}: unknown key {key:?} is ignored");
            }
        }

        let mut worlds = BTreeMap::new();
        let mut explicit_worlds = BTreeMap::new();
        for (dimension, section) in world_sections {
            let toml::Value::Table(mut section) = section else {
                return Err(format!("worlds.{dimension:?}: expected a table"));
            };
            rename_tables(&mut section);
            let mut rules = world_defaults.clone();
            let mut set = BTreeSet::new();
            for (key, value) in flatten(&section) {
                let known = set_rule(&mut rules, &key, value)
                    .map_err(|e| format!("worlds.{dimension:?}.{key}: {e}"))?;
                if known {
                    set.extend(rule_keys(&key));
                } else {
                    let hint = if ServerRules::RULES.iter().any(|r| r.key == key) {
                        " (a server-wide key cannot be set per world)"
                    } else {
                        ""
                    };
                    log::warn!(
                        "{HYBRID_FILE}: unknown key {key:?} in worlds.{dimension:?} is ignored{hint}"
                    );
                }
            }
            explicit_worlds.insert(dimension.clone(), set);
            worlds.insert(dimension, rules);
        }

        let shadowed = overrides::Shadowed::capture(
            env.values.keys(),
            &explicit,
            &explicit_worlds,
            &server,
            &world_defaults,
            &worlds,
        );
        explicit.extend(env.values.keys().cloned());
        env.apply(&mut server)?;
        env.apply(&mut world_defaults)?;
        for rules in worlds.values_mut() {
            env.apply(rules)?;
        }
        overrides.extend(shadowed.report(profile, &server, &world_defaults, &worlds));
        for (place, rules) in std::iter::once(("", &world_defaults))
            .chain(worlds.iter().map(|(d, r)| (d.as_str(), r)))
        {
            let generator = &rules.generation.generator;
            let prefix = if place.is_empty() {
                String::new()
            } else {
                format!("worlds.{place:?}.")
            };
            match plugin_generator(generator) {
                Some(Ok(_)) => {}
                _ if generator.is_empty() => {}
                Some(Err(e)) => return Err(format!("{prefix}generation.generator: {e}")),
                None => {
                    return Err(format!(
                        "{prefix}generation.generator: {generator:?} is no plugin generator \
                         (plugin:<name>[:<id>] or bukkit:<Plugin>[:<id>])"
                    ));
                }
            }
        }

        let config = Config {
            properties,
            profile,
            server,
            world_defaults,
            worlds,
            extra_worlds,
            schedule,
            explicit,
            explicit_worlds,
        };
        Ok((config, overrides))
    }

    /// Whether the operator set `key` at the top level of `hybrid.toml` or in an
    /// environment variable (not only in a world's section).
    pub fn is_explicit(&self, key: &str) -> bool {
        self.explicit.contains(key)
    }

    /// Whether the operator set `key` in the section of the world `dimension`.
    pub fn is_explicit_in(&self, dimension: &str, key: &str) -> bool {
        self.explicit_worlds
            .get(dimension)
            .is_some_and(|set| set.contains(key))
    }

    /// The value of `key` in the server rules or the world defaults.
    pub fn value(&self, key: &str) -> Option<toml::Value> {
        self.server
            .get(key)
            .or_else(|| self.world_defaults.get(key))
    }

    /// Changes the default of `key` where the operator did not set it: `change` gets the
    /// current value and returns the new one (`None` keeps it), for the server rules, the world
    /// defaults and every world section that does not set the key. Returns the old and the new
    /// value of the server rules or the world defaults when they changed.
    pub fn adapt_default(
        &mut self,
        key: &str,
        change: impl Fn(&toml::Value) -> Option<toml::Value>,
    ) -> Result<Option<(toml::Value, toml::Value)>, String> {
        if self.is_explicit(key) {
            return Ok(None);
        }
        let mut changed = None;
        if let Some(old) = self.server.get(key)
            && let Some(new) = change(&old).filter(|new| *new != old)
        {
            self.server
                .set(key, &new)
                .map_err(|e| format!("{key}: {e}"))?;
            changed = Some((old, new));
        }
        if let Some(old) = self.world_defaults.get(key)
            && let Some(new) = change(&old).filter(|new| *new != old)
        {
            self.world_defaults
                .set(key, &new)
                .map_err(|e| format!("{key}: {e}"))?;
            changed = Some((old, new));
        }
        for (dimension, rules) in &mut self.worlds {
            if self
                .explicit_worlds
                .get(dimension)
                .is_some_and(|set| set.contains(key))
            {
                continue;
            }
            if let Some(old) = rules.get(key)
                && let Some(new) = change(&old).filter(|new| *new != old)
            {
                rules.set(key, &new).map_err(|e| format!("{key}: {e}"))?;
            }
        }
        Ok(changed)
    }

    /// The rules of a world, by its dimension key (e.g. `minecraft:the_nether`).
    pub fn world_rules(&self, dimension: &str) -> WorldRules {
        self.worlds
            .get(dimension)
            .unwrap_or(&self.world_defaults)
            .clone()
    }
}

/// Whether `worlds.<key>` is a server rule and not a world's section.
fn is_worlds_rule(key: &str) -> bool {
    ServerRules::RULES
        .iter()
        .any(|r| r.key.strip_prefix("worlds.") == Some(key))
}

/// Keys that were replaced by several rules: the old key sets each of them.
const REPLACED_KEYS: &[(&str, &[&str])] = &[(
    // Split per mob category (#326); it covered monsters, ambient and water mobs.
    "performance.spawning.spawn-interval",
    &[
        "performance.spawning.monster-interval",
        "performance.spawning.ambient-interval",
        "performance.spawning.axolotls-interval",
        "performance.spawning.underground-water-creature-interval",
        "performance.spawning.water-creature-interval",
        "performance.spawning.water-ambient-interval",
    ],
)];

/// The rule keys a key of `hybrid.toml` sets: itself, or the rules that replaced it.
fn rule_keys(key: &str) -> Vec<String> {
    match REPLACED_KEYS.iter().find(|(old, _)| *old == key) {
        Some((_, keys)) => keys.iter().map(|k| (*k).to_owned()).collect(),
        None => vec![key.to_owned()],
    }
}

/// Sets one key of `hybrid.toml` in `rules`; `Ok(false)` if the key is not one of them.
fn set_rule<R: RuleSet>(rules: &mut R, key: &str, value: &toml::Value) -> Result<bool, String> {
    match REPLACED_KEYS.iter().find(|(old, _)| *old == key) {
        Some((_, keys)) => {
            let mut known = false;
            for new in *keys {
                known |= rules.set(new, value)?;
            }
            Ok(known)
        }
        None => rules.set(key, value),
    }
}

/// Overrides from environment variables `HYBRID_<KEY>`.
#[derive(Clone, Debug, Default)]
pub struct EnvOverrides {
    profile: Option<String>,
    values: BTreeMap<String, String>,
}

impl EnvOverrides {
    /// Reads the overrides of the current process.
    pub fn from_process() -> EnvOverrides {
        #[cfg(feature = "embedding")]
        if let Some(values) = HOST
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            return Self::from_vars(values.clone());
        }
        Self::from_vars(hybrid_platform::env::vars())
    }

    /// Reads the overrides from `(name, value)` pairs. Empty values are ignored, and so is
    /// [`KEEP`] for the profile and for rules with a fixed set of values (booleans and
    /// enumerations): panels offer it to keep the file's or the profile's value.
    pub fn from_vars(vars: impl IntoIterator<Item = (String, String)>) -> EnvOverrides {
        let vars: BTreeMap<String, String> =
            vars.into_iter().filter(|(_, v)| !v.is_empty()).collect();
        let mut overrides = EnvOverrides {
            profile: vars.get("HYBRID_PROFILE").filter(|p| *p != KEEP).cloned(),
            values: BTreeMap::new(),
        };
        for rule in ServerRules::RULES.iter().chain(WorldRules::RULES) {
            let fixed = rule.value.ty == ValueType::Bool || !rule.value.choices.is_empty();
            let name = env_name(rule.key);
            let value = vars.get(&name).or_else(|| {
                let former = former_env_name(rule.key)?;
                let value = vars.get(&former)?;
                log::info!("{former} is read as {name}, its new name: rename the variable");
                Some(value)
            });
            if let Some(value) = value
                && !(fixed && value == KEEP)
            {
                overrides.values.insert(rule.key.to_owned(), value.clone());
            }
        }
        overrides
    }

    fn apply<R: RuleSet>(&self, rules: &mut R) -> Result<(), String> {
        for (key, raw) in &self.values {
            // A bare word that is not valid TOML is taken as a string; so is anything but a
            // string or a list for a text rule (a numeric password stays text).
            let text = R::RULES
                .iter()
                .any(|r| r.key == key && r.value.ty == ValueType::Text);
            let value = match raw.parse::<toml::Value>() {
                Ok(v @ (toml::Value::String(_) | toml::Value::Array(_))) => v,
                Ok(v) if !text => v,
                _ => toml::Value::String(raw.clone()),
            };
            rules
                .set(key, &value)
                .map_err(|e| format!("{}: {e}", env_name(key)))?;
        }
        Ok(())
    }
}

/// The environment variable that overrides a dotted key.
pub fn env_name(key: &str) -> String {
    format!(
        "HYBRID_{}",
        key.to_ascii_uppercase()
            .replace('.', "__")
            .replace('-', "_")
    )
}

/// Flattens nested tables into dotted keys. Arrays and other values are leaves.
fn flatten(table: &toml::Table) -> Vec<(String, &toml::Value)> {
    fn walk<'a>(prefix: &str, table: &'a toml::Table, out: &mut Vec<(String, &'a toml::Value)>) {
        for (key, value) in table {
            let full = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            match value {
                toml::Value::Table(inner) => walk(&full, inner, out),
                leaf => out.push((full, leaf)),
            }
        }
    }
    let mut out = Vec::new();
    walk("", table, &mut out);
    out
}

/// The bytes of `server.properties` and its text (`None` while it does not exist).
fn read_properties(path: &Path) -> Result<(Option<Vec<u8>>, Option<String>), ConfigError> {
    let raw = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(ConfigError::io(path, &e)),
    };
    // Java reads `.properties` as ISO-8859-1 unless escaped; accept UTF-8 as well.
    let text = raw.as_ref().map(|bytes| match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().copied().map(char::from).collect(),
    });
    Ok((raw, text))
}

/// Sets keys of `server.properties` in `dir` (written atomically with every known key, like
/// the start does), for programs that edit the settings of a stopped server (the web shell's
/// `settings set`). Every key must be a known one and every value valid as written: a value
/// the server would replace or clamp is refused, and nothing is written.
pub fn set_properties(dir: &Path, values: &[(&str, String)]) -> Result<(), ConfigError> {
    let path = dir.join(PROPERTIES_FILE);
    let (_, text) = read_properties(&path)?;
    let mut map = text.as_deref().map(properties::parse).unwrap_or_default();
    for (key, value) in values {
        if !ServerProperties::KEYS.contains(key) {
            return Err(ConfigError::new(&path, format!("unknown key {key}")));
        }
        map.insert((*key).to_owned(), value.clone());
    }
    let mut written = map.clone();
    ServerProperties::from_map(&map).write_to_map(&mut written);
    for (key, value) in values {
        if written.get(*key) != Some(value) {
            return Err(ConfigError::new(
                &path,
                format!("invalid value for {key}: {value:?}"),
            ));
        }
    }
    edit::write_atomic(&path, &properties::render(&written)).map_err(|e| ConfigError::io(&path, &e))
}

/// Loads `server.properties` and writes it back with every known key (Vanilla does the same).
fn load_properties(path: &Path, write: bool) -> Result<ServerProperties, ConfigError> {
    let (raw, existing) = read_properties(path)?;
    let text_ok = raw.as_ref().is_none_or(|b| std::str::from_utf8(b).is_ok());
    let read = existing
        .as_deref()
        .map(properties::parse)
        .unwrap_or_default();
    let mut map = read.clone();
    let typed = ServerProperties::from_map(&map);
    typed.write_to_map(&mut map);
    let rendered = properties::render(&map);
    if write && existing.as_deref() != Some(rendered.as_str()) {
        if let Some(raw) = &raw {
            keep_damaged_properties(path, raw, &read, &map, text_ok);
        }
        // Like Vanilla, a file that cannot be written (read-only) is no reason not to start.
        if let Err(e) = write_private(path, rendered) {
            log::warn!(
                "Cannot write {}: {e}. The server runs with its values; new keys and \
                 corrections are not saved.",
                path.display()
            );
        }
    }
    // `HYBRID_<KEY>` (e.g. `HYBRID_SERVER_PORT`) overrides a key for this run only; the
    // file keeps its own value. An empty variable is ignored, so is `default` for keys with a
    // fixed set of values. A replaced value of the file is logged.
    let vars = overrides::property_vars(variable);
    let (properties, report) = overrides::apply_properties(&typed, &vars);
    for o in &report {
        o.log();
    }
    Ok(properties)
}

/// Before `server.properties` is written back: when it was damaged (not text, garbage keys)
/// or held invalid values that are replaced by defaults, the original is kept next to it as
/// `server.properties.<unix time>.bak` and the log says what was replaced.
fn keep_damaged_properties(
    path: &Path,
    raw: &[u8],
    read: &BTreeMap<String, String>,
    written: &BTreeMap<String, String>,
    text_ok: bool,
) {
    let replaced: Vec<String> = read
        .iter()
        .filter(|(k, _)| ServerProperties::KEYS.contains(&k.as_str()))
        .filter_map(|(k, v)| {
            let new = written.get(k)?;
            (new != v).then(|| format!("{k}={v} -> {new}"))
        })
        .collect();
    let garbage = read.keys().any(|k| {
        !k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    });
    if replaced.is_empty() && !garbage && text_ok {
        return;
    }
    let secs = hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let name = path.file_name().map_or_else(
        || "server.properties".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let copy = path.with_file_name(format!("{name}.{secs}.bak"));
    let kept = write_private(&copy, raw);
    let what = if replaced.is_empty() {
        "is damaged (lines that are no key=value settings)".to_owned()
    } else {
        format!(
            "has invalid values, replaced by their defaults: {}",
            replaced.join(", ")
        )
    };
    match kept {
        Ok(()) => log::warn!(
            "{} {what}. The original is kept as {}.",
            path.display(),
            copy.display()
        ),
        Err(e) => log::warn!(
            "{} {what}. Could not keep a copy ({}: {e}).",
            path.display(),
            copy.display()
        ),
    }
}

/// `value` of the rule `key` as it may appear in the log: secrets are redacted.
pub(crate) fn loggable(key: &str, value: &toml::Value) -> String {
    ServerRules::RULES
        .iter()
        .chain(WorldRules::RULES)
        .find(|r| r.key == key)
        .map_or_else(|| value.to_string(), |r| r.loggable(value))
}

/// Writes `contents` to `path`. A file that does not exist yet is created readable only by its
/// owner (on Unix), since configuration files may hold secrets; an existing file keeps its
/// permissions.
pub fn write_private(path: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    use std::io::Write as _;
    let mut file = fs::owner_only(
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true),
    )
    .open(path)?;
    file.write_all(contents.as_ref())
}

/// Logs a warning when `path`, which holds `secrets`, is readable by every user of the machine
/// (Unix).
pub fn warn_if_world_readable(path: &Path, secrets: &str) {
    if fs::metadata(path).is_ok_and(|m| fs::readable_by_everyone(&m)) {
        log::warn!(
            "{} holds {secrets} and is readable by every user of this machine: restrict it \
             (chmod 600)",
            path.display()
        );
    }
}

/// The comment above `profile` in `hybrid.toml`.
const PROFILE_HINT: &str = "# \"vanilla\" reproduces Vanilla behaviour as exactly as possible; \
                            \"balanced\" (default) is faster than Vanilla without changing \
                            anything players notice.\n";

/// `text` with `profile = "vanilla"` after its leading comments (top-level keys must come
/// before the first table).
fn with_vanilla_profile(text: &str) -> String {
    let mut head = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if !(trimmed.is_empty() || trimmed.starts_with('#')) {
            break;
        }
        head += line.len();
    }
    let (comments, rest) = text.split_at(head);
    let newline = if comments.is_empty() || comments.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    format!("{comments}{newline}{PROFILE_HINT}profile = \"vanilla\"\n{rest}")
}

/// Keeps the original `server.properties` of a Bukkit, Spigot or Paper server in
/// [`migrate::BACKUP_DIR`] before Hybrid writes it back with its keys (once).
fn backup_properties(dir: &Path) -> Result<(), ConfigError> {
    let from = dir.join(PROPERTIES_FILE);
    let backup = dir.join(migrate::BACKUP_DIR);
    let to = backup.join(PROPERTIES_FILE);
    if !from.is_file() || to.exists() {
        return Ok(());
    }
    fs::create_dir_all(&backup).map_err(|e| ConfigError::io(&backup, &e))?;
    // Readable by the owner only: the file holds the RCON password.
    let mut options = fs::OpenOptions::new();
    fs::owner_only(options.write(true).create_new(true));
    let mut source = fs::File::open(&from).map_err(|e| ConfigError::io(&from, &e))?;
    let mut copy = options.open(&to).map_err(|e| ConfigError::io(&to, &e))?;
    io::copy(&mut source, &mut copy).map_err(|e| ConfigError::io(&to, &e))?;
    log::info!(
        "Kept the original {PROPERTIES_FILE} in {}/",
        migrate::BACKUP_DIR
    );
    Ok(())
}

/// Whether `name` can be the name of an extra world: letters, digits, `_`, `-` and `.`, at
/// most 64, not starting with `.`.
pub fn valid_world_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// The `hybrid.toml` written on first start: the default profile and every rule, commented
/// out with its documentation and its value in that profile.
pub fn default_hybrid_toml() -> String {
    hybrid_toml(Profile::default(), &BTreeMap::new(), "")
}

/// A `hybrid.toml` of `profile`: every rule commented out with its documentation and its
/// value in that profile, except the rules of `set` (key → value and where it comes from),
/// which are set. `intro` is added to the leading comment.
pub(crate) fn hybrid_toml(
    profile: Profile,
    set: &BTreeMap<String, (toml::Value, String)>,
    intro: &str,
) -> String {
    let mut out = String::from(
        "# Hybrid configuration. Vanilla's options are in server.properties.\n\
         #\n\
         # A profile presets every rule: vanilla, balanced, spigot,\n\
         # performance (balanced plus Hybrid's optimizations that deviate a little from\n\
         # Vanilla) or crowd (performance plus crowd mode, for thousands of players in\n\
         # one place).\n\
         # Uncomment a key to override the profile. Per-world overrides go into\n\
         # [worlds.\"minecraft:the_nether\"] sections with the same keys.\n\
         # Extra worlds besides level-name (own folder, seed and generator) go into\n\
         # [extra-worlds.<name>] sections: environment = \"normal\" | \"nether\" |\n\
         # \"the_end\", generator = \"normal\" | \"flat\" | \"void\" | \"amplified\" |\n\
         # \"large_biomes\" | a data pack dimension key | \"plugin:<name>[:<id>]\" |\n\
         # \"bukkit:<Plugin>[:<id>]\", seed = \"\", generate-structures.\n\
         # Environment variables HYBRID_<KEY> override the file, e.g.\n\
         # HYBRID_PERFORMANCE__TICK__PARALLEL_DIMENSIONS=false.\n",
    );
    let _ = writeln!(out, "{intro}");
    let _ = writeln!(out, "{PROFILE_HINT}profile = \"{profile}\"");
    render_rules(&mut out, &ServerRules::for_profile(profile), set);
    render_rules(&mut out, &WorldRules::for_profile(profile), set);
    out
}

fn render_rules<R: RuleSet>(
    out: &mut String,
    rules: &R,
    set: &BTreeMap<String, (toml::Value, String)>,
) {
    let mut group = "";
    for info in R::RULES {
        if info.group != group {
            group = info.group;
            let _ = write!(out, "\n[{group}]\n");
        }
        for line in info.doc.lines() {
            let _ = writeln!(out, "#{line}");
        }
        if let Some((min, max)) = info.range {
            let _ = writeln!(out, "# Range: {min}..={max}.");
        }
        if info.restart {
            let _ = writeln!(out, "# Needs a restart.");
        }
        if let Some((value, source)) = set.get(info.key) {
            let _ = writeln!(out, "# Migrated from {source}.");
            let _ = writeln!(out, "{} = {value}", info.name);
        } else if let Some(value) = rules.get(info.key) {
            let _ = writeln!(out, "#{} = {value}", info.name);
        }
    }
}

/// A configuration file could not be read or is invalid.
#[derive(Debug)]
pub struct ConfigError {
    /// The file.
    pub path: PathBuf,
    /// What is wrong.
    pub message: String,
}

impl ConfigError {
    fn io(path: &Path, error: &io::Error) -> ConfigError {
        ConfigError {
            path: path.to_owned(),
            message: error.to_string(),
        }
    }

    fn new(path: &Path, message: String) -> ConfigError {
        ConfigError {
            path: path.to_owned(),
            message,
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for ConfigError {}

#[cfg(feature = "embedding")]
static HOST: std::sync::RwLock<Option<BTreeMap<String, String>>> = std::sync::RwLock::new(None);

/// Freeze the host's configuration for this run, including edits and reloads.
#[cfg(feature = "embedding")]
pub fn host_variables(values: Option<BTreeMap<String, String>>) {
    *HOST
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = values;
}

fn variable(name: &str) -> Option<String> {
    #[cfg(feature = "embedding")]
    if let Some(values) = HOST
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
    {
        return values.get(name).cloned();
    }
    hybrid_platform::env::var(name).ok()
}
