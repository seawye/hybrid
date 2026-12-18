//! Paper-compatible `/paper` admin commands: `version`, `dumpplugins`, `entity list`,
//! `chunkinfo`, and `mobcaps`.

use std::sync::Arc;

use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, PaperOp};
use hybrid_config::{Config, VanillaOr};
use hybrid_data::entity::EntityTypeId;
use hybrid_plugin_host::PluginEntry;
use hybrid_protocol::text::style;
use hybrid_protocol::text::{Color, Component, NamedColor};

use super::hybrid_cmd::{not_running, short, world_arg};
use super::plugins_cmd;
use super::source::CommandSource;
use crate::diagnostics::{self, Detail, WorldSnapshot};
use crate::frame::Frame;
use crate::server::Server;
use crate::world::WorldId;

/// Vanilla mob cap defaults per category (`MobCategory`).
const VANILLA_CAPS: [(&str, u16); 7] = [
    ("monster", 70),
    ("creature", 10),
    ("ambient", 15),
    ("axolotls", 5),
    ("underground_water_creature", 5),
    ("water_creature", 5),
    ("water_ambient", 20),
];

/// Runs a `/paper` subcommand.
pub(crate) fn run(
    op: PaperOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    server: &Frame,
) -> Result<i32, CommandError> {
    let global = &*server.global;
    let frame = server.shared();
    match op {
        PaperOp::Version => Ok(plugins_cmd::version(None, source, global)),
        PaperOp::DumpPlugins => {
            let list = global.plugin.plugins.list();
            for line in dump_plugins_lines(&list) {
                source.send_system(&global.parts(), line);
            }
            Ok(i32::try_from(list.len()).unwrap_or(i32::MAX))
        }
        PaperOp::EntityList => {
            let world = world_arg(parsed, global)?;
            gather_and_send(&frame, source, Detail::Entities(None), world, |_, worlds, only| {
                entity_list_lines(worlds, only)
            })
        }
        PaperOp::ChunkInfo => {
            let world = world_arg(parsed, global)?;
            gather_and_send(&frame, source, Detail::Chunks, world, |_, worlds, only| {
                chunkinfo_lines(worlds, only)
            })
        }
        PaperOp::Mobcaps => {
            let world = world_arg(parsed, global)?;
            gather_and_send(&frame, source, Detail::Entities(None), world, |config, worlds, only| {
                mobcaps_lines(config, worlds, only)
            })
        }
    }
}

fn gather_and_send<F>(
    frame: &Arc<Frame>,
    source: &CommandSource,
    detail: Detail,
    only: Option<WorldId>,
    render: F,
) -> Result<i32, CommandError>
where
    F: FnOnce(&Config, &[WorldSnapshot], Option<&str>) -> Vec<Component> + Send + 'static,
{
    let handle = frame.handle.get().ok_or_else(not_running)?;
    let source = source.clone();
    handle.run_global(move |server: &mut Server| {
        let only_name = only.and_then(|w| {
            server
                .global()
                .world
                .dimensions
                .name(w)
                .map(str::to_owned)
        });
        let config = server.config().clone();
        let global = Arc::clone(server.global_arc());
        server.gather_worlds(
            move |w| (only.is_none_or(|o| o == w.id())).then(|| diagnostics::snapshot(w, detail)),
            move |snapshots| {
                let snapshots: Vec<WorldSnapshot> = snapshots.into_iter().flatten().collect();
                for line in render(&config, &snapshots, only_name.as_deref()) {
                    source.send_system(&global.parts(), line);
                }
            },
        );
    });
    Ok(1)
}

fn named(text: impl Into<String>, color: NamedColor) -> Component {
    Component::text(text).color(Color::Named(color))
}

fn where_label(only: Option<&str>) -> String {
    only.map_or_else(|| "all worlds".to_owned(), |w| short(w).to_owned())
}

/// Formats `/paper dumpplugins`: every loaded/disabled plugin grouped by provider with versions.
fn dump_plugins_lines(list: &[PluginEntry]) -> Vec<Component> {
    let mut lines = vec![style::header(Component::text(format!(
        "Plugin Dump ({} total)",
        list.len()
    )))];
    if list.is_empty() {
        lines.push(named("No plugins loaded.", NamedColor::Gray));
        return lines;
    }
    let mut sorted: Vec<&PluginEntry> = list.iter().collect();
    sorted.sort_by(|a, b| {
        a.group
            .as_deref()
            .unwrap_or("")
            .cmp(b.group.as_deref().unwrap_or(""))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    for entry in sorted {
        let group = entry.group.as_deref().unwrap_or("Hybrid");
        let ok = entry.enabled && entry.reason.is_empty();
        let status_color = if ok {
            NamedColor::Green
        } else {
            NamedColor::Red
        };
        let status_text = if ok { "enabled" } else { "disabled" };
        let mut line = named(format!("[{group}] "), NamedColor::Aqua)
            .append(named(entry.name.clone(), status_color))
            .append(named(format!(" v{}", entry.version), NamedColor::White))
            .append(named(format!(" ({status_text})"), NamedColor::Gray));
        if !entry.reason.is_empty() {
            line = line.append(named(format!(" - {}", entry.reason), NamedColor::Red));
        }
        lines.push(line);
    }
    lines
}

/// Formats `/paper entity list [<world>]`.
fn entity_list_lines(worlds: &[WorldSnapshot], only: Option<&str>) -> Vec<Component> {
    let total: usize = worlds.iter().map(|w| w.entities).sum();
    let mut types: Vec<(EntityTypeId, usize)> = Vec::new();
    for w in worlds {
        for &(kind, n) in &w.types {
            match types.iter_mut().find(|(k, _)| *k == kind) {
                Some((_, count)) => *count = count.saturating_add(n),
                None => types.push((kind, n)),
            }
        }
    }
    types.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut lines = vec![style::header(Component::text(format!(
        "Entities in {} ({} total)",
        where_label(only),
        style::number(u64::try_from(total).unwrap_or(u64::MAX))
    )))];
    if types.is_empty() {
        lines.push(named("No loaded entities.", NamedColor::Gray));
        return lines;
    }
    for (kind, count) in types.into_iter().take(20) {
        let name = kind.name().strip_prefix("minecraft:").unwrap_or(kind.name());
        lines.push(
            named(format!("  {count:>5} "), NamedColor::Yellow)
                .append(named(name, NamedColor::White)),
        );
    }
    lines
}

/// Formats `/paper chunkinfo [<world>]`.
fn chunkinfo_lines(worlds: &[WorldSnapshot], only: Option<&str>) -> Vec<Component> {
    let mut lines = vec![style::header(Component::text(format!(
        "Chunk Info ({})",
        where_label(only)
    )))];
    if worlds.is_empty() {
        lines.push(named("No loaded worlds.", NamedColor::Gray));
        return lines;
    }
    let mut total_chunks = 0usize;
    let mut total_full = 0usize;
    let mut total_be = 0usize;
    for w in worlds {
        total_chunks = total_chunks.saturating_add(w.chunks);
        total_full = total_full.saturating_add(w.full_chunks);
        total_be = total_be.saturating_add(w.block_entities);
        lines.push(
            named(format!("{}: ", short(&w.dimension)), NamedColor::Gold)
                .append(named(
                    format!(
                        "{} loaded ({} full), {} block entities ({} ticking), {} players",
                        w.chunks, w.full_chunks, w.block_entities, w.ticking_block_entities, w.players
                    ),
                    NamedColor::White,
                )),
        );
    }
    if worlds.len() > 1 {
        lines.push(named(
            format!(
                "Total: {total_chunks} loaded ({total_full} full), {total_be} block entities"
            ),
            NamedColor::Gray,
        ));
    }
    lines
}

/// Resolves the configured mob cap for one category in `world_dim`.
fn configured_cap(config: &Config, world_dim: &str, category: &str, vanilla: u16) -> u16 {
    let spawning = &config.world_rules(world_dim).spawning;
    let rule = match category {
        "monster" => spawning.monster_cap,
        "creature" => spawning.creature_cap,
        "ambient" => spawning.ambient_cap,
        "axolotls" => spawning.axolotls_cap,
        "underground_water_creature" => spawning.underground_water_creature_cap,
        "water_creature" => spawning.water_creature_cap,
        "water_ambient" => spawning.water_ambient_cap,
        _ => VanillaOr::Vanilla,
    };
    match rule {
        VanillaOr::Vanilla => vanilla,
        VanillaOr::Value(v) => v,
    }
}

/// Formats `/paper mobcaps [<world>]`.
fn mobcaps_lines(config: &Config, worlds: &[WorldSnapshot], only: Option<&str>) -> Vec<Component> {
    let mut lines = vec![style::header(Component::text(format!(
        "Mob Caps ({})",
        where_label(only)
    )))];
    if worlds.is_empty() {
        lines.push(named("No loaded worlds.", NamedColor::Gray));
        return lines;
    }
    for w in worlds {
        lines.push(named(
            format!("World {} ({} players):", short(&w.dimension), w.players),
            NamedColor::Gold,
        ));
        for &(category, vanilla) in &VANILLA_CAPS {
            let cap = configured_cap(config, &w.dimension, category, vanilla);
            let current: usize = w
                .types
                .iter()
                .filter(|(kind, _)| kind.info().category == category)
                .map(|(_, n)| *n)
                .sum();
            let color = if cap > 0 && current >= usize::from(cap) {
                NamedColor::Red
            } else {
                NamedColor::Green
            };
            lines.push(
                named(format!("  {category}: "), NamedColor::Gray)
                    .append(named(format!("{current} / {cap}"), color)),
            );
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dump_plugins_formats_enabled_and_disabled_entries() {
        let entries = vec![
            PluginEntry {
                group: Some("Paper".to_owned()),
                name: "AuthMe".to_owned(),
                version: "6.0.1".to_owned(),
                description: String::new(),
                authors: Vec::new(),
                website: String::new(),
                enabled: true,
                reason: String::new(),
            },
            PluginEntry {
                group: None,
                name: "hybrid-voice".to_owned(),
                version: "1.0.0".to_owned(),
                description: String::new(),
                authors: Vec::new(),
                website: String::new(),
                enabled: false,
                reason: "port busy".to_owned(),
            },
        ];
        let lines = dump_plugins_lines(&entries);
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn chunkinfo_and_mobcaps_render_snapshots() {
        let zombie = EntityTypeId::by_name("minecraft:zombie").expect("zombie");
        let worlds = vec![WorldSnapshot {
            dimension: "minecraft:overworld".to_owned(),
            chunks: 120,
            full_chunks: 100,
            entities: 14,
            block_entities: 8,
            ticking_block_entities: 2,
            players: 1,
            types: vec![(zombie, 14)],
            ..WorldSnapshot::default()
        }];
        let config = Config::from_parts(
            hybrid_config::ServerProperties::default(),
            hybrid_config::toml::Table::new(),
            &hybrid_config::EnvOverrides::default(),
        )
        .expect("default config");
        assert_eq!(chunkinfo_lines(&worlds, None).len(), 2);
        assert_eq!(entity_list_lines(&worlds, None).len(), 2);
        assert_eq!(mobcaps_lines(&config, &worlds, None).len(), 2 + VANILLA_CAPS.len());
    }
}
