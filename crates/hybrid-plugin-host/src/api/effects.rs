//! Which `[global]` and `[host]` functions may change a world or a player in a way a session
//! replay compares (`PluginHost::interventions`). `[write]` calls always count, `[read]` calls
//! never. Every `[global]` and `[host]` function of the definition is in exactly one of
//! [`CHANGES`] and [`NO_CHANGE`] (a test checks it); one in neither counts as a change.

/// Functions by interface table that may change a world, a player or what the simulation
/// depends on (game rules, time, weather, scores, recipes, chunk tickets, world generation,
/// console commands, packets fed in as a client's).
pub(crate) const CHANGES: &[(&str, &[&str])] = &[
    ("Advancements", &["load", "remove"]),
    ("Chunks", &["write_queued", "request"]),
    ("Entities", &["move_now"]),
    (
        "Commands",
        &["run_console", "grant", "revoke", "remove", "set_storage"],
    ),
    ("Data", &["modify_registry"]),
    ("FakePlayers", &["place", "remove"]),
    (
        "Maps",
        &["set_info", "create", "colors", "set_plugin_drawn"],
    ),
    (
        "Network",
        &[
            "receive",
            "receive_connection",
            "hold_configuration",
            "release_configuration",
            "reconfigure",
        ],
    ),
    ("MenuTargets", &["open_remote", "close_remote"]),
    ("Players", &["move_to", "move_now", "save_data"]),
    ("Recipes", &["add", "remove", "clear"]),
    (
        "Scoreboard",
        &[
            "objective_add",
            "objective_remove",
            "objective_display",
            "score_set",
            "score_reset",
            "team_add",
            "team_remove",
            "team_join",
            "team_leave",
            "team_set",
            "objective_set",
            "objective_set_format",
            "score_set_locked",
            "score_set_display",
            "score_set_format",
        ],
    ),
    (
        "Server",
        &[
            "access_set",
            "set_pause_allowed",
            "set_spawn_protection",
            "start_pregen",
            "set_pause_when_empty",
            "set_respawn_world",
            "request_sprint",
        ],
    ),
    (
        "Slots",
        &[
            "generator",
            "populator",
            "mark_post_processing",
            "density_function",
        ],
    ),
    ("Structures", &["store", "forget"]),
    ("Trim", &["remove", "restore"]),
    ("Worldgen", &["transform"]),
    (
        "Worlds",
        &[
            "set_time",
            "set_weather",
            "set_game_rule",
            "set_view_distance",
            "set_simulation_distance",
        ],
    ),
];

/// Functions that change nothing a replay compares: reads, what only clients see (messages,
/// titles, sounds, boss bars, fake blocks), the plugin's own state (configuration, item stacks
/// it holds, its containers, services, schedules, listeners), registrations whose callbacks
/// count themselves, and administration whose effect the recording keeps (kicks and transfers
/// are leaves, a restart ends the session).
pub(crate) const NO_CHANGE: &[(&str, &[&str])] = &[
    (
        "Entities",
        &[
            "discard_prepared",
            "prepared_property",
            "set_prepared_property",
            "prepared_attribute",
            "set_prepared_base",
            "prepared_slot",
            "set_prepared_slot",
            "prepared_data",
            "watch_removal",
        ],
    ),
    // Audio only the voice chat's clients hear, and the plugins' own codecs and channels.
    (
        "Audio",
        &[
            "provider_register",
            "provider_unregister",
            "distance",
            "open",
            "update",
            "target",
            "frame",
            "close",
            "codec_open",
            "codec",
            "category",
            "category_remove",
            "voice_state",
        ],
    ),
    // The motion packets kept for the plugin that holds the player, read off its connection.
    ("FakePlayers", &["take_packet"]),
    ("MenuStorage", &["track", "deposits"]),
    (
        "Services",
        &[
            "placeholder_register",
            "placeholder_unregister",
            "placeholder_resolve",
            "placeholder_value",
            "economy_register",
            "economy_unregister",
            "economy_has_account",
            "economy_create_account",
            "economy_balance",
            "economy_change",
            "economy_text",
            "economy_digits",
            "groups_register",
            "groups_unregister",
            "groups_list",
            "groups_value",
            "groups_listen",
            "groups_changed",
            "protection_register",
            "protection_unregister",
            "may",
            "providers",
        ],
    ),
    ("Advancements", &["list", "info", "toast"]),
    ("FakePlayers", &["take_packet"]),
    (
        "Translations",
        &["add", "set_default_locale", "clear", "pattern"],
    ),
    ("Bedrock", &["player", "send_form"]),
    (
        "Blocks",
        &[
            "parse_state",
            "state_text",
            "state_type",
            "face_sturdy",
            "state_shape",
            "state_outline",
        ],
    ),
    (
        "BossBars",
        &[
            "create", "remove", "get", "set", "set_name", "show", "list", "info",
        ],
    ),
    (
        "Chunks",
        &[
            "capture_nbt",
            "read_queued",
            "capture_queued",
            "release_capture",
        ],
    ),
    (
        "Client",
        &[
            "bar_create",
            "bar_set",
            "bar_show",
            "bar_release",
            "board_create",
            "board_objective",
            "board_objective_remove",
            "board_display",
            "board_score",
            "board_score_reset",
            "board_team",
            "board_team_remove",
            "board_team_members",
            "board_show",
            "board_release",
            "set_border",
            "animate",
            "block_damage",
            "level_event",
            "show_health",
            "show_experience",
            "show_effect",
            "hide_effect",
            "camera",
            "clear_title",
            "show_screen",
            "look_at",
            "show_op_level",
            "show_block_entity",
            "fake_spawn",
            "fake_move",
            "fake_data",
            "fake_equipment",
            "fake_show",
            "fake_remove",
            "tab_entry",
            "tab_remove",
            "tab_listed",
            "map_update",
            "store_cookie",
            "request_cookie",
            "server_links",
            "chat_completions",
            "entity_view",
        ],
    ),
    (
        "Commands",
        &[
            "update",
            "server_commands",
            "add",
            "register_permission",
            "has_permission",
            "storage",
            "storage_keys",
            "answer",
            "hold_answer",
            "release_answer",
        ],
    ),
    (
        "Data",
        &[
            "server_rule",
            "registry_entries",
            "registry_entry",
            "registry_tags",
            "tag_entries",
            "data_pack_dir",
            "data_packs",
            "block_type",
            "item_type",
            "block_state_info",
            "entity_type",
            "attribute",
            "config_load",
            "config_string",
            "config_int",
            "config_float",
            "config_bool",
            "config_toml",
            "config_set",
            "config_save",
            "key",
            "key_name",
            "game",
        ],
    ),
    (
        "Events",
        &[
            "subscribe",
            "unsubscribe",
            "kind_of",
            "fire",
            "fired_kinds",
            "take_stages",
            "fire_voice",
            "set_armed",
        ],
    ),
    (
        "Hosting",
        &[
            "reserve_entity_ids",
            "set_hosted",
            "vanilla_server_jar",
            "add_child",
            "remove_child",
            "set_child_state",
            "set_hang_report",
        ],
    ),
    (
        "Inventories",
        &[
            "create_container",
            "release_container",
            "container_slot",
            "set_container_slot",
            "container_version",
        ],
    ),
    (
        "Items",
        &[
            "create",
            "from_snbt",
            "to_snbt",
            "from_nbt",
            "to_nbt",
            "copy",
            "release",
            "kind",
            "count",
            "set_count",
            "same",
            "component",
            "set_component",
            "data",
            "set_data",
            "remove_data",
            "data_keys",
            "enchant_with_levels",
            "damage_item",
            "fuel_ticks",
            "components",
            "set_components",
            "reset_component",
            "wire_len",
            "from_wire",
            "to_wire",
        ],
    ),
    (
        "Lifecycle",
        &[
            "data_dir",
            "plugins",
            "provide_service",
            "withdraw_service",
            "find_service",
            "keep_awake",
        ],
    ),
    ("Maps", &["info", "holders"]),
    (
        "Network",
        &[
            "send",
            "send_plugin_message",
            "send_connection",
            "set_login_profile",
            "subscribe",
            "unsubscribe",
            "packet_id",
            "packet_name",
            "protocol_version",
            "register_channel",
            "subscribe_transactions",
            "unsubscribe_transactions",
            "send_transaction",
            "decode",
            "encode",
            "subscribe_http",
            "unsubscribe_http",
            "http_write",
            "http_close",
        ],
    ),
    (
        "Players",
        &[
            "online",
            "find",
            "name",
            "info",
            "client",
            "send_message",
            "send_action_bar",
            "send_title",
            "set_tab_list",
            "play_sound",
            "stop_sound",
            "spawn_particle",
            "kick",
            "transfer",
            "saved_data",
            "send_block_changes",
            "send_sign",
            "send_equipment",
            "push_resource_pack",
            "pop_resource_pack",
            "set_list_name",
            "set_list_order",
            "play_times",
            "position",
            "positions",
            "set_display_name",
            "display_name",
            "list_name",
            "profile_properties",
            "known",
            "send_chat",
            "delete_chat",
            "hidden_by_default",
            "item_use_hand",
            "find_known",
            "lookup_profile",
            "click_callback",
        ],
    ),
    ("Recipes", &["list", "info"]),
    (
        "Scheduler",
        &["of_entity", "schedule", "cancel", "current", "thread_ctx"],
    ),
    (
        "Scoreboard",
        &[
            "score",
            "team_of",
            "teams",
            "team",
            "objectives",
            "scores",
            "holders",
        ],
    ),
    (
        "Server",
        &[
            "stats",
            "version",
            "motd",
            "set_motd",
            "broadcast",
            "access_get",
            "access_list",
            "tick_state",
            "save_players",
            "save_players_now",
            "whitelist_enforced",
            "set_whitelist_enforced",
            "spawn_protection",
            "respawn_world",
            "maintenance",
            "set_maintenance",
            "schedule_restart",
            "cancel_restart",
            "start_backup",
            "cancel_pregen",
            "tick_times",
            "tick_window",
            "resources",
            "set_max_players",
            "update_resources",
            "next_entity_id",
            "frozen_ticks_to_run",
            "ban_entries",
            "idle_timeout",
            "default_game_mode",
        ],
    ),
    (
        "Slots",
        &["permissions", "player_data", "permissions_with_location"],
    ),
    ("Structures", &["load", "save", "find", "info", "release"]),
    (
        "Trim",
        &[
            "world",
            "generator",
            "dimension",
            "regions",
            "scan_region",
            "places",
            "poi_places",
            "run_create",
            "runs",
            "run_info",
            "run_read",
            "run_write",
            "run_remove",
            "undo_files",
            "backup",
            "busy",
        ],
    ),
    (
        "Worlds",
        &[
            "list",
            "info",
            "find",
            "create",
            "unload",
            "unload_now",
            "save_now",
            "time",
            "weather",
            "game_rule",
            "view_distance",
            "simulation_distance",
            "open",
            "particles",
            "play_sound",
            "plan_feature",
        ],
    ),
];

/// Whether `function` of the interface table `table` (a `[global]` or `[host]` function) may
/// change what a replay compares: listed in [`CHANGES`], or in neither list.
pub(crate) const fn changes(table: &str, function: &str) -> bool {
    !listed(NO_CHANGE, table, function) || listed(CHANGES, table, function)
}

const fn listed(list: &[(&str, &[&str])], table: &str, function: &str) -> bool {
    let mut i = 0;
    while i < list.len() {
        if same(list[i].0, table) {
            let mut j = 0;
            while j < list[i].1.len() {
                if same(list[i].1[j], function) {
                    return true;
                }
                j += 1;
            }
        }
        i += 1;
    }
    false
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `[global]` and `[host]` function is classified exactly once, and every listed one
    /// exists: a new function cannot change a world unnoticed by session recordings.
    #[test]
    fn every_global_and_host_function_is_classified() {
        let mut missing = Vec::new();
        let mut known = Vec::new();
        for (_, unit) in hybrid_abi::UNITS {
            for interface in unit.interfaces {
                for f in interface.functions {
                    if f.owner != "global" && f.owner != "host" {
                        continue;
                    }
                    known.push((interface.table, f.name));
                    let yes = listed(CHANGES, interface.table, f.name);
                    let no = listed(NO_CHANGE, interface.table, f.name);
                    if yes == no {
                        missing.push(format!("{}::{} ({})", interface.table, f.name, f.owner));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "classify in CHANGES or NO_CHANGE (exactly one): {missing:?}"
        );
        for (table, functions) in CHANGES.iter().chain(NO_CHANGE) {
            for f in *functions {
                assert!(
                    known.contains(&(*table, *f)),
                    "{table}::{f} is no [global] or [host] function"
                );
            }
        }
        assert!(changes("Worlds", "set_time"));
        assert!(!changes("Players", "send_message"));
        assert!(changes("Nothing", "unknown"));
    }

    /// Every host function the voice chat plugin (`plugins/hybrid-voice`) calls, by table.
    /// Free servers run it while their sessions are recorded for replays, so none may count as
    /// an intervention; its event handlers change no record. Keep in step with the plugin.
    const VOICE_PLUGIN_CALLS: &[(&str, &[&str])] = &[
        ("Lifecycle", &["data_dir"]),
        (
            "Data",
            &[
                "config_load",
                "config_string",
                "config_int",
                "config_float",
                "config_bool",
                "server_rule",
            ],
        ),
        ("Network", &["register_channel", "send_plugin_message"]),
        ("Events", &["subscribe", "fire_voice"]),
        ("Commands", &["add"]),
        (
            "Players",
            &["position", "positions", "send_message", "name"],
        ),
    ];

    #[test]
    fn the_voice_plugin_changes_nothing_a_replay_compares() {
        for (table, functions) in VOICE_PLUGIN_CALLS {
            for f in *functions {
                assert!(!changes(table, f), "{table}::{f} counts as an intervention");
            }
        }
    }

    /// Every host function the tab-list numbers plugin (`plugins/hybrid-tablist`) calls, by
    /// table. The public server runs it while its sessions are recorded for replays, so none
    /// may count as an intervention; its join handler changes no record. Keep in step with the
    /// plugin.
    const TABLIST_PLUGIN_CALLS: &[(&str, &[&str])] = &[
        (
            "Data",
            &["config_load", "config_string", "config_int", "config_bool"],
        ),
        ("Events", &["subscribe"]),
        ("Scheduler", &["schedule", "cancel"]),
        ("Server", &["stats"]),
        ("Players", &["online", "set_tab_list"]),
    ];

    #[test]
    fn the_tablist_plugin_changes_nothing_a_replay_compares() {
        for (table, functions) in TABLIST_PLUGIN_CALLS {
            for f in *functions {
                assert!(!changes(table, f), "{table}::{f} counts as an intervention");
            }
        }
    }

    /// Every host function the distant terrain plugin (`hybrid-distant`) calls with
    /// `generate = false`, by table. It reads chunks through captures and only sends plugin
    /// messages, so servers that record their sessions for replays can run it so: none may
    /// count as an intervention; its event handlers change no record. With `generate` it also
    /// calls `Chunks::request`, which counts (it generates chunks). Keep in step with the
    /// plugin.
    const DISTANT_PLUGIN_CALLS: &[(&str, &[&str])] = &[
        ("Data", &["config_load", "config_int", "config_bool"]),
        ("Network", &["register_channel", "send_plugin_message"]),
        ("Events", &["subscribe"]),
        ("Scheduler", &["schedule"]),
        ("Players", &["position", "positions"]),
        ("Worlds", &["info"]),
        (
            "Chunks",
            &["capture_queued", "capture_nbt", "release_capture"],
        ),
    ];

    #[test]
    fn the_distant_plugin_changes_nothing_a_replay_compares() {
        for (table, functions) in DISTANT_PLUGIN_CALLS {
            for f in *functions {
                assert!(!changes(table, f), "{table}::{f} counts as an intervention");
            }
        }
    }
}
