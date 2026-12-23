//! The settings of `bukkit.yml` and `spigot.yml` in Paper's own files: newer Paper builds of
//! 26.4 move them into `config/` and the worlds' `paper-world.yml`, partly under other names, and
//! delete the two files.

use super::{BUKKIT_YML, Migrator, PAPER_GLOBAL, PAPER_WORLD_MAP, SPIGOT_WORLD, Scope, Yaml};

/// Where Paper keeps the world setting `spigot` of `spigot.yml`; `None` where its own table
/// has the setting already.
fn paper_path(spigot: &str) -> Option<String> {
    let (section, key) = spigot.split_once('.').unwrap_or(("", spigot));
    Some(match (section, key) {
        ("", "view-distance" | "simulation-distance") => format!("chunks.{key}"),
        ("", "item-despawn-rate" | "arrow-despawn-rate") => format!("entities.spawning.{key}"),
        ("", "max-tnt-per-tick") => format!("fixes.{key}"),
        ("merge-radius", "exp") => "entities.behavior.merge-radius.experience".to_owned(),
        ("merge-radius", _) => format!("entities.behavior.merge-radius.{key}"),
        ("entity-activation-range", _) => format!("entities.activation-range.{key}"),
        ("entity-tracking-range", _) => {
            let kind = if key == "misc" {
                key
            } else {
                key.trim_end_matches('s')
            };
            format!("entities.tracking-range.{kind}")
        }
        ("ticks-per", _) => format!("tick-rates.{key}"),
        _ => return None,
    })
}

/// The plugin generator of the world `name`: the file and YAML path it is in and its text.
pub(super) fn world_generator<'a>(
    bukkit: Option<&'a Yaml>,
    paper: Option<&'a Yaml>,
    name: &str,
) -> Option<(&'static str, String, &'a str)> {
    [
        (BUKKIT_YML, "worlds", bukkit),
        (PAPER_GLOBAL, "world-generators", paper),
    ]
    .into_iter()
    .find_map(|(file, section, yml)| {
        let text = yml?
            .at(&[section, name, "generator"])
            .and_then(Yaml::text)?;
        (!text.is_empty()).then(|| (file, format!("{section}.{name}.generator"), text))
    })
}

impl Migrator {
    /// Paper's own settings of `scope` in `file`; `defaults` are those of every world.
    pub(super) fn paper_world(
        &mut self,
        scope: &Scope,
        file: &str,
        yml: &Yaml,
        defaults: Option<&Yaml>,
    ) {
        self.apply_all(scope, file, "", yml, PAPER_WORLD_MAP);
        self.merged_world(scope, file, yml);
        self.anti_xray(scope, file, yml, defaults);
    }

    /// The settings of `spigot.yml`'s `world-settings` in Paper's world file `file`.
    fn merged_world(&mut self, scope: &Scope, file: &str, yml: &Yaml) {
        for mapping in SPIGOT_WORLD {
            if let Some(path) = paper_path(mapping.path) {
                self.apply(scope, file, "", yml, &path, mapping);
            }
        }
    }
}
