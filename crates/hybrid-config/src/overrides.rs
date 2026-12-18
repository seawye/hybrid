//! Settings that an environment variable `HYBRID_<KEY>` (e.g. a Pterodactyl panel variable)
//! takes over from a different value in `server.properties` or `hybrid.toml`. They are
//! logged on every start, so a value in a file is never ignored silently.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::{
    HYBRID_FILE, PROPERTIES_FILE, Profile, PropertyKind, RuleSet, ServerProperties, ServerRules,
    WorldRules, env_name,
};

/// The value of a panel's dropdown that keeps the file's (or the profile's) value.
pub const KEEP: &str = "default";

/// A value of a file that an environment variable replaces for this run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Override {
    /// The file that holds the replaced value.
    pub file: &'static str,
    /// The key in that file (`worlds."<dimension>".<key>` inside a world's section).
    pub key: String,
    /// The environment variable.
    pub env: String,
    /// The value of the variable, in effect for this run.
    pub value: String,
    /// The value in the file, ignored for this run.
    pub file_value: String,
    /// The variable holds the default (Minecraft's, or the profile's): most likely a value a
    /// panel filled in, not one the operator chose.
    pub default: bool,
}

impl Override {
    /// Logs the override: a warning when the variable only holds the default.
    pub fn log(&self) {
        if self.default {
            log::warn!("{self}");
        } else {
            log::info!("{self}");
        }
    }
}

impl fmt::Display for Override {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Override {
            file,
            key,
            env,
            value,
            file_value,
            default,
        } = self;
        if *default {
            write!(
                f,
                "{key}: {env}={value:?} (the default) overrides {file_value:?} of {file}, so \
                 the file's value is ignored. Clear the variable (in a panel: empty or \
                 \"{KEEP}\") to use the file's value"
            )
        } else {
            write!(
                f,
                "{key}: {env}={value:?} overrides {file_value:?} of {file} for this run. Clear \
                 the variable (in a panel: empty or \"{KEEP}\") to let the file decide"
            )
        }
    }
}

/// The `server.properties` keys set by a variable of `var`, with their values. Empty
/// variables are ignored, and so is [`KEEP`] for keys with a fixed set of values.
pub(crate) fn property_vars(var: impl Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    ServerProperties::INFO
        .iter()
        .filter_map(|info| {
            let value = var(&env_name(info.key)).filter(|v| !v.is_empty())?;
            let fixed = matches!(info.kind, PropertyKind::Bool | PropertyKind::Enum(_));
            (!(fixed && value == KEEP)).then_some((info.key, value))
        })
        .collect()
}

/// The value of this process's variable for the `server.properties` key `key`, if one
/// replaces the file's value (see [`property_vars`]).
pub fn property_override(key: &str) -> Option<String> {
    let env = env_name(key);
    crate::variable(&env)
        .and_then(|value| property_vars(|name| (name == env).then(|| value.clone())).pop())
        .map(|(_, value)| value)
}

/// Applies the variables to the values of the file. Returns the values of this run and the
/// keys where a variable replaces a different value of the file; keys a panel sets itself
/// (address and port) are left out of the report.
pub(crate) fn apply_properties(
    file: &ServerProperties,
    vars: &[(&'static str, String)],
) -> (ServerProperties, Vec<Override>) {
    if vars.is_empty() {
        return (file.clone(), Vec::new());
    }
    let mut before = BTreeMap::new();
    file.write_to_map(&mut before);
    let mut map = before.clone();
    for (key, value) in vars {
        map.insert((*key).to_owned(), value.clone());
    }
    let effective = ServerProperties::from_map(&map);
    let mut after = BTreeMap::new();
    effective.write_to_map(&mut after);
    let mut defaults = BTreeMap::new();
    ServerProperties::default().write_to_map(&mut defaults);
    let report = vars
        .iter()
        .filter_map(|(key, _)| {
            let info = ServerProperties::INFO.iter().find(|i| i.key == *key)?;
            let (value, file_value) = (after.get(*key)?, before.get(*key)?);
            (info.panel && value != file_value).then(|| {
                let shown = |v: &String| {
                    if info.secret {
                        "<redacted>".to_owned()
                    } else {
                        v.clone()
                    }
                };
                Override {
                    file: PROPERTIES_FILE,
                    key: (*key).to_owned(),
                    env: env_name(key),
                    value: shown(value),
                    file_value: shown(file_value),
                    default: defaults.get(*key) == Some(value),
                }
            })
        })
        .collect();
    (effective, report)
}

/// The report for `HYBRID_PROFILE` when it selects another profile than the file.
pub(crate) fn profile_override(env: Option<&str>, file: Option<&str>) -> Option<Override> {
    let (value, file_value) = (
        Profile::parse_or_retired(env?)?,
        Profile::parse_or_retired(file?)?,
    );
    (value != file_value).then(|| Override {
        file: HYBRID_FILE,
        key: "profile".to_owned(),
        env: "HYBRID_PROFILE".to_owned(),
        value: value.name().to_owned(),
        file_value: file_value.name().to_owned(),
        default: value == Profile::default(),
    })
}

/// The values `hybrid.toml` sets for rules that variables are about to replace, captured
/// before the variables are applied.
pub(crate) struct Shadowed {
    /// `(dimension of a world's section, key, the file's value)`.
    values: Vec<(Option<String>, String, toml::Value)>,
}

impl Shadowed {
    /// Captures the file's values of `env_keys` that the file sets: at the top level
    /// (`explicit`) or in a world's section (`explicit_worlds`).
    pub(crate) fn capture<'a>(
        env_keys: impl Iterator<Item = &'a String>,
        explicit: &BTreeSet<String>,
        explicit_worlds: &BTreeMap<String, BTreeSet<String>>,
        server: &ServerRules,
        world_defaults: &WorldRules,
        worlds: &BTreeMap<String, WorldRules>,
    ) -> Shadowed {
        let mut values = Vec::new();
        for key in env_keys {
            if explicit.contains(key)
                && let Some(value) = server.get(key).or_else(|| world_defaults.get(key))
            {
                values.push((None, key.clone(), value));
            }
            for (dimension, set) in explicit_worlds {
                if set.contains(key)
                    && let Some(value) = worlds.get(dimension).and_then(|r| r.get(key))
                {
                    values.push((Some(dimension.clone()), key.clone(), value));
                }
            }
        }
        Shadowed { values }
    }

    /// The captured values that the variables changed, against the rules after the variables
    /// were applied.
    pub(crate) fn report(
        self,
        profile: Profile,
        server: &ServerRules,
        world_defaults: &WorldRules,
        worlds: &BTreeMap<String, WorldRules>,
    ) -> Vec<Override> {
        let preset = (
            ServerRules::for_profile(profile),
            WorldRules::for_profile(profile),
        );
        let secret = |key: &str| {
            ServerRules::RULES
                .iter()
                .chain(WorldRules::RULES)
                .any(|r| r.key == key && r.secret)
        };
        self.values
            .into_iter()
            .filter_map(|(dimension, key, file_value)| {
                let value = match &dimension {
                    None => server.get(&key).or_else(|| world_defaults.get(&key)),
                    Some(d) => worlds.get(d).and_then(|r| r.get(&key)),
                }?;
                if value == file_value {
                    return None;
                }
                let default =
                    preset.0.get(&key).or_else(|| preset.1.get(&key)) == Some(value.clone());
                let shown = |v: toml::Value| match v {
                    _ if secret(&key) => "<redacted>".to_owned(),
                    toml::Value::String(s) => s,
                    other => other.to_string(),
                };
                Some(Override {
                    file: HYBRID_FILE,
                    env: env_name(&key),
                    key: match &dimension {
                        None => key.clone(),
                        Some(d) => format!("worlds.{d:?}.{key}"),
                    },
                    value: shown(value),
                    file_value: shown(file_value),
                    default,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
