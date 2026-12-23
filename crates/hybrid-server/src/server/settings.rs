//! Settings the server derives from its configuration at startup.

use std::sync::Arc;
use std::thread::JoinHandle;

use hybrid_config::{Config, RuleSet};

/// The switches of `performance.structure-searches` of a world.
pub(crate) fn structure_searches(
    rules: &hybrid_config::WorldRules,
) -> hybrid_game::level::StructureSearchSettings {
    let s = &rules.structure_searches;
    hybrid_game::level::StructureSearchSettings {
        treasure_maps: s.treasure_maps,
        trade_maps_find_discovered: s.trade_maps_find_discovered,
        loot_maps_find_discovered: s.loot_maps_find_discovered.map(|find| find),
        dolphin_treasure: s.dolphin_treasure,
        in_background: s.in_background,
    }
}

/// The command parser limits from `hybrid.toml` (`commands.*`).
pub(super) fn command_limits(config: &Config) -> hybrid_command::limits::Limits {
    let c = &config.server.commands;
    let size = |v: u32| usize::try_from(v).unwrap_or(usize::MAX);
    hybrid_command::limits::Limits {
        max_command_length: size(c.max_command_length),
        max_suggestion_input: size(c.max_suggestion_input),
        max_suggestions: size(c.max_suggestions),
        max_message_length: size(c.max_message_length),
        max_nbt_depth: c.max_nbt_depth,
        max_nbt_path_nodes: size(c.max_nbt_path_nodes),
        max_selector_options: size(c.max_selector_options),
        max_message_selectors: size(c.max_message_selectors),
        max_redirect_depth: size(c.max_redirect_depth),
    }
}

/// The chat settings: secure chat is enforced when `enforce-secure-profile` is on, the server
/// runs in online mode and Mojang's keys could be fetched (`enforceSecureProfile`).
pub(super) fn chat_settings(
    config: &Config,
    services_keys: Option<JoinHandle<Result<Vec<Vec<u8>>, String>>>,
) -> hybrid_game::player::ChatSettings {
    use hybrid_game::player::{ChatSettings, ServicesKeys};
    let keys = match services_keys.map(JoinHandle::join) {
        Some(Ok(Ok(keys))) => ServicesKeys::from_der(keys.iter().map(Vec::as_slice)),
        Some(Ok(Err(e))) => {
            log::warn!("Failed to fetch Mojang's services keys, chat cannot be verified: {e}");
            ServicesKeys::default()
        }
        Some(Err(_)) | None => ServicesKeys::default(),
    };
    let p = &config.properties;
    ChatSettings {
        enforce_secure: p.enforce_secure_profile && p.online_mode && !keys.is_empty(),
        keys: Arc::new(keys),
        chat_spam_threshold: p.chat_spam_threshold_seconds.saturating_mul(20),
        command_spam_threshold: p.command_spam_threshold_seconds.saturating_mul(20),
        max_pending_messages: usize::try_from(config.server.chat.max_pending_messages)
            .unwrap_or(4096),
        count_refused_commands: config.server.commands.count_refused_commands,
        book_resolution_for_everyone: config.server.commands.book_resolution_for_everyone,
        joined_parse_error: config.server.commands.joined_parse_error,
        max_data_bytes: usize::try_from(config.server.commands.max_data_bytes).unwrap_or(0),
    }
}

impl super::Server {
    /// Starts, restarts or stops the tunnel to match `tunnel.*` (#673).
    pub(super) fn apply_tunnel(&mut self) {
        if let Some(net) = &mut self.net {
            crate::tunnel::apply(net, &self.config, &self.dir);
            net.apply_updates(&self.config);
        }
    }

    /// Checks for new releases (`updates`) from now on; the server binary turns it on, tests
    /// do not.
    pub fn check_updates(&mut self) {
        if let Some(net) = &mut self.net {
            net.updates = Some(crate::updates::Updates::new(self.global.host.clone()));
            net.apply_updates(&self.config);
        }
    }

    /// Reads `multiversion-blocks.toml` and `multiversion-resource-packs.toml` again
    /// (`/hybrid reload config`), if the network runs; the warnings about their entries.
    pub(crate) fn reload_multiversion(&self) -> Vec<String> {
        let Some(net) = &self.net else {
            return Vec::new();
        };
        let mut warnings = crate::net::load_stand_ins(&self.dir, &net.stand_ins);
        warnings.extend(crate::admin::load_resource_packs(
            &self.dir,
            &self.config.properties,
            &net.resource_packs,
        ));
        warnings
    }

    /// The server owner's stand-in blocks for older clients, while the network runs.
    pub(crate) fn stand_ins(&self) -> Option<&hybrid_multiversion::StandIns> {
        Some(&self.net.as_ref()?.stand_ins)
    }

    /// The update check, in the server binary (see [`Self::check_updates`]).
    pub(crate) fn updates(&self) -> Option<&crate::updates::Updates> {
        self.net.as_ref()?.updates.as_ref()
    }

    /// The tunnel, while it is on.
    pub(crate) fn tunnel(&self) -> Option<&hybrid_net::tunnel::Tunnel> {
        self.net.as_ref()?.tunnel.as_ref()
    }

    /// The server folder (configuration files and worlds).
    pub(crate) fn dir(&self) -> &std::path::Path {
        &self.dir
    }
}

/// Adds the rules that differ between `old` and `new` to `report`.
pub(super) fn changed_rules<R: RuleSet>(
    old: &R,
    new: &R,
    world: Option<&str>,
    report: &mut super::ReloadReport,
) {
    for info in R::RULES {
        if old.get(info.key) == new.get(info.key) {
            continue;
        }
        let key = match world {
            Some(w) => format!("{w}/{}", info.key),
            None => info.key.to_owned(),
        };
        let list = if info.restart {
            &mut report.restart
        } else {
            &mut report.applied
        };
        if !list.contains(&key) {
            list.push(key);
        }
    }
}
