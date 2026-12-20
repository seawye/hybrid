use super::*;
use crate::{Config, EnvOverrides};

fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let pairs: Vec<(String, String)> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |name| {
        pairs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

#[test]
fn property_vars_skip_empty_and_keep() {
    let found = property_vars(vars(&[
        ("HYBRID_DIFFICULTY", "default"),
        ("HYBRID_WHITE_LIST", "default"),
        ("HYBRID_MAX_PLAYERS", ""),
        ("HYBRID_MOTD", "default"),
        ("HYBRID_HARDCORE", "false"),
    ]));
    assert_eq!(found.len(), 2);
    assert!(found.contains(&("motd", "default".to_owned())));
    assert!(found.contains(&("hardcore", "false".to_owned())));
}

#[test]
fn properties_report_replaced_file_values() {
    let file = ServerProperties::from_map(
        &[
            ("difficulty", "hard"),
            ("max-players", "20"),
            ("motd", "Hello"),
            ("rcon.password", "secret"),
            ("server-port", "25566"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
    );
    let set: Vec<(&'static str, String)> = vec![
        ("difficulty", "easy".to_owned()),
        ("max-players", "50".to_owned()),
        ("motd", "Hello".to_owned()),
        ("rcon.password", "other".to_owned()),
        ("server-port", "25565".to_owned()),
    ];
    let (effective, report) = apply_properties(&file, &set);
    assert_eq!(effective.max_players, 50);
    assert_eq!(effective.server_port, 25565);
    let lines: Vec<(&str, &str, &str, bool)> = report
        .iter()
        .map(|o| {
            (
                o.key.as_str(),
                o.value.as_str(),
                o.file_value.as_str(),
                o.default,
            )
        })
        .collect();
    assert_eq!(
        lines,
        vec![
            ("difficulty", "easy", "hard", true),
            ("max-players", "50", "20", false),
            ("rcon.password", "<redacted>", "<redacted>", false),
        ]
    );
    assert!(
        report[0]
            .to_string()
            .contains("HYBRID_DIFFICULTY=\"easy\" (the default)")
    );
    assert_eq!(apply_properties(&file, &[]).1, Vec::new());
}

fn build(toml: &str, env: &[(&str, &str)]) -> (Config, Vec<Override>) {
    let env = EnvOverrides::from_vars(env.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    match Config::build(ServerProperties::default(), toml.parse().unwrap(), &env) {
        Ok(built) => built,
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn profile_of_the_file_wins_over_keep_and_is_reported() {
    let (config, report) = build("profile = \"vanilla\"\n", &[("HYBRID_PROFILE", KEEP)]);
    assert_eq!(config.profile, Profile::Vanilla);
    assert_eq!(report, Vec::new());

    let (config, report) = build(
        "profile = \"vanilla\"\n",
        &[("HYBRID_PROFILE", "balanced")],
    );
    assert_eq!(config.profile, Profile::Balanced);
    assert_eq!(report.len(), 1);
    assert_eq!(
        (
            report[0].key.as_str(),
            report[0].file_value.as_str(),
            report[0].default
        ),
        ("profile", "vanilla", true)
    );
}

#[test]
fn rules_report_only_replaced_file_values() {
    let toml = "profile = \"balanced\"\n\
                [performance.budget]\ncpu = 2.0\n\
                [exploits]\ntnt-duplication = true\n\
                [worlds.\"minecraft:the_nether\".exploits]\ncarpet-duplication = true\n";
    let (_, report) = build(
        toml,
        &[
            ("HYBRID_PERFORMANCE__BUDGET__CPU", "4"),
            ("HYBRID_EXPLOITS__TNT_DUPLICATION", "true"),
            ("HYBRID_EXPLOITS__CARPET_DUPLICATION", "false"),
            ("HYBRID_EXPLOITS__RAIL_DUPLICATION", "true"),
        ],
    );
    let mut lines: Vec<(&str, &str, &str, bool)> = report
        .iter()
        .map(|o| {
            (
                o.key.as_str(),
                o.value.as_str(),
                o.file_value.as_str(),
                o.default,
            )
        })
        .collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        vec![
            ("performance.budget.cpu", "4.0", "2.0", false),
            (
                "worlds.\"minecraft:the_nether\".exploits.carpet-duplication",
                "false",
                "true",
                true
            ),
        ]
    );
}

#[test]
fn retired_profile_names_still_select_their_replacement() {
    for (old, new) in [
        ("paper", Profile::Balanced),
        ("technical", Profile::Vanilla),
    ] {
        let (config, _) = build("", &[("HYBRID_PROFILE", old)]);
        assert_eq!(config.profile, new, "HYBRID_PROFILE={old}");
        let (config, _) = build(&format!("profile = \"{old}\"\n"), &[]);
        assert_eq!(config.profile, new, "profile = {old:?}");
    }
    assert!(
        Config::build(
            ServerProperties::default(),
            "profile = \"folia\"\n".parse().unwrap(),
            &EnvOverrides::default()
        )
        .is_err()
    );
}

#[test]
fn retired_profile_in_the_file_is_rewritten_once() {
    for (old, new) in [("paper", "balanced"), ("technical", "vanilla")] {
        let dir = std::env::temp_dir().join(format!(
            "hybrid-retired-profile-{old}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(crate::HYBRID_FILE);
        std::fs::write(&file, format!("# mine\nprofile = \"{old}\" # chosen\n")).unwrap();
        let config = Config::load(&dir).unwrap();
        assert_eq!(config.profile.name(), new);
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, format!("# mine\nprofile = \"{new}\" # chosen\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn voice_section_moves_once_into_the_voice_plugin() {
    let dir = std::env::temp_dir().join(format!("hybrid-voice-move-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(crate::HYBRID_FILE);
    let original =
        "profile = \"vanilla\"\n\n[voice]\nenabled = true\nport = 24500\nhost = \"play.example\"\n";
    std::fs::write(&file, original).unwrap();
    Config::load(&dir).unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap().trim_end(),
        "profile = \"vanilla\""
    );
    let plugin = dir
        .join("plugins")
        .join(crate::VOICE_PLUGIN)
        .join("config.toml");
    let moved: toml::Table = std::fs::read_to_string(&plugin).unwrap().parse().unwrap();
    assert_eq!(
        moved.get("port").and_then(toml::Value::as_integer),
        Some(24500)
    );
    assert_eq!(
        moved.get("host").and_then(toml::Value::as_str),
        Some("play.example")
    );
    assert!(!moved.contains_key("enabled"));
    // An existing plugin configuration is never overwritten.
    std::fs::write(&file, original).unwrap();
    std::fs::write(&plugin, "port = 1\n").unwrap();
    Config::load(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(&plugin).unwrap(), "port = 1\n");
    assert!(!std::fs::read_to_string(&file).unwrap().contains("voice"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn former_parallel_chunk_ticks_name_is_read_and_rewritten() {
    let dir = std::env::temp_dir().join(format!("hybrid-renamed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(crate::HYBRID_FILE);
    std::fs::write(
        &file,
        "profile = \"balanced\"\n\n# mine\n[performance.region-threading]\nenabled = false\n\
         tile-size = 24\nentity-lanes = 4\n\n\
         [worlds.\"minecraft:the_nether\".performance.region-threading]\ntile-size = 8\n\
         enabled = false\n\
         [worlds.\"minecraft:the_nether\".performance.parallel-chunk-ticks]\nenabled = true\n",
    )
    .unwrap();
    let config = Config::load(&dir).unwrap();
    let overworld = config
        .world_rules("minecraft:overworld")
        .parallel_chunk_ticks;
    assert!(!overworld.enabled);
    assert_eq!(overworld.tile_size, 24);
    let nether = config
        .world_rules("minecraft:the_nether")
        .parallel_chunk_ticks;
    assert!(nether.enabled);
    assert_eq!(nether.tile_size, 8);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("region-threading"), "{text}");
    assert!(text.contains("# mine\n[performance.parallel-chunk-ticks]\nenabled = false\n"));
    // The variables' former names still set the rules.
    let env = EnvOverrides::from_vars([(
        "HYBRID_PERFORMANCE__REGION_THREADING__TILE_SIZE".to_owned(),
        "12".to_owned(),
    )]);
    let table = "[performance.region-threading]\nenabled = false\n"
        .parse()
        .unwrap();
    let config = Config::from_parts(ServerProperties::default(), table, &env).unwrap();
    let rules = config
        .world_rules("minecraft:overworld")
        .parallel_chunk_ticks;
    assert_eq!((rules.enabled, rules.tile_size), (false, 12));
    let _ = std::fs::remove_dir_all(&dir);
}
