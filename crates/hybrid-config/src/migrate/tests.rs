use std::path::PathBuf;

use super::*;
use crate::{AntiXrayMode, Config, VanillaOr};

/// A fresh folder below the system's temporary folder.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-migrate-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn yaml_reads_what_bukkit_and_paper_write() {
    let yml = Yaml::parse(
        "# comment\n_version: 31\nanti-xray:\n  enabled: false # off\n  hidden-blocks:\n  - copper_ore\n  - 'gold_ore'\n  \
         empty: []\n  flow: [a, \"b\"]\nmessages:\n  long: <red>first line\n    second: line\n  next: \"x: y\"\n\
         minecraft:overworld:\n  read-only:\n    environment: nether\n  meta: {}\n",
    );
    assert_eq!(yml.at(&["_version"]), Some(&Yaml::Scalar("31".into())));
    assert_eq!(
        yml.at(&["anti-xray", "enabled"]).and_then(Yaml::bool),
        Some(false)
    );
    assert_eq!(
        yml.at(&["anti-xray", "hidden-blocks"]),
        Some(&Yaml::List(vec!["copper_ore".into(), "gold_ore".into()]))
    );
    assert_eq!(yml.at(&["anti-xray", "empty"]), Some(&Yaml::List(vec![])));
    assert_eq!(
        yml.at(&["anti-xray", "flow"]),
        Some(&Yaml::List(vec!["a".into(), "b".into()]))
    );
    assert_eq!(
        yml.at(&["messages", "long"]).and_then(Yaml::text),
        Some("<red>first line")
    );
    assert_eq!(
        yml.at(&["messages", "next"]).and_then(Yaml::text),
        Some("x: y")
    );
    assert_eq!(
        yml.at(&["minecraft:overworld", "read-only", "environment"])
            .and_then(Yaml::text),
        Some("nether")
    );
    let mut leaves = Vec::new();
    yml.leaves("", &mut leaves);
    assert!(
        leaves.contains(&"minecraft:overworld.meta".to_owned()),
        "{leaves:?}"
    );
    assert!(!leaves.iter().any(|l| l.contains("second")), "{leaves:?}");
}

#[test]
fn durations_and_conversions() {
    assert_eq!(ticks("10s"), Some(200));
    assert_eq!(ticks("5t"), Some(5));
    assert_eq!(ticks("1m"), Some(1200));
    assert_eq!(ticks("x"), None);
    let s = |v: &str| Yaml::Scalar(v.to_owned());
    let vanilla = toml::Value::String("vanilla".into());
    assert_eq!(
        convert(&s("default"), Conv::OrVanilla),
        Ok(Some(vanilla.clone()))
    );
    assert_eq!(
        convert(&s("70"), Conv::OrVanillaAt(70)),
        Ok(Some(vanilla.clone()))
    );
    assert_eq!(convert(&s("-1"), Conv::PositiveOrVanillaAt(70)), Ok(None));
    assert_eq!(
        convert(&s("50"), Conv::PositiveOrVanillaAt(70)),
        Ok(Some(toml::Value::Integer(50)))
    );
    assert_eq!(
        convert(&s("-1.0"), Conv::Radius),
        Ok(Some(toml::Value::Float(0.5)))
    );
    assert_eq!(
        convert(&s("10000"), Conv::Seconds),
        Ok(Some(toml::Value::Integer(10)))
    );
    assert!(convert(&s("EIGENCRAFT"), Conv::Redstone).is_err());
}

/// A Paper 26 folder as Paper and Multiverse leave it: the migrated `hybrid.toml` loads and
/// carries the changed settings, the generators and the extra worlds.
#[test]
fn a_paper_folder_becomes_a_hybrid_toml() {
    let dir = folder("paper");
    write(
        &dir,
        "server.properties",
        "level-name=world\nview-distance=8\n",
    );
    write(
        &dir,
        BUKKIT_YML,
        "settings:\n  allow-end: true\nspawn-limits:\n  monsters: 50\n  animals: 10\nticks-per:\n  autosave: 6000\n\
         worlds:\n  world:\n    generator: PlotMe\n",
    );
    write(
        &dir,
        SPIGOT_YML,
        "settings:\n  bungeecord: false\nworld-settings:\n  default:\n    view-distance: default\n    \
         entity-activation-range:\n      animals: 24\n      monsters: 32\n    seed-village: 10387312\n  \
         world_nether:\n    view-distance: 6\n",
    );
    write(
        &dir,
        PAPER_GLOBAL,
        "_version: 31\nproxies:\n  velocity:\n    enabled: true\n    online-mode: false\n    secret: s3cret\n\
         misc:\n  max-joins-per-tick: 5\ntime:\n  affects-all-worlds: true\n",
    );
    write(
        &dir,
        PAPER_WORLD_DEFAULTS,
        "_version: 31\nanticheat:\n  anti-xray:\n    enabled: false\n    engine-mode: 1\n    hidden-blocks:\n    \
         - copper_ore\nentities:\n  behavior:\n    inactive-mob-goal-selector-throttle-rate: disabled\n\
         misc:\n  redstone-implementation: EIGENCRAFT\n",
    );
    write(
        &dir,
        "world/dimensions/minecraft/the_nether/paper-world.yml",
        "_version: 31\nanticheat:\n  anti-xray:\n    enabled: true\n",
    );
    for world in ["overworld", "voidw", "skylands", "cave"] {
        write(
            &dir,
            &format!("world/dimensions/minecraft/{world}/data/minecraft/world_gen_settings.dat"),
            "",
        );
    }
    write(
        &dir,
        MULTIVERSE_WORLDS,
        "minecraft:overworld:\n  generator: ''\n  read-only:\n    environment: normal\n    legacy-world-name: world\n\
         minecraft:voidw:\n  auto-load: true\n  generator: VoidWorldGenerator\n  read-only:\n    environment: normal\n    \
         legacy-world-name: voidw\nminecraft:skylands:\n  generator: ''\n  read-only:\n    environment: nether\n    \
         legacy-world-name: skylands\nminecraft:gone:\n  read-only:\n    environment: normal\n    legacy-world-name: gone\n\
         town:mine:\n  read-only:\n    environment: custom\n    legacy-world-name: world_town_mine\n\
         minecraft:cave:\n  read-only:\n    environment: custom\n    legacy-world-name: world_minecraft_cave\n",
    );
    let config = Config::load(&dir).unwrap();
    let text = fs::read_to_string(dir.join(crate::HYBRID_FILE)).unwrap();
    assert!(
        text.contains(
            "# Migrated from spigot.yml world-settings.default.entity-activation-range.animals: 24."
        ),
        "{text}"
    );
    assert_eq!(config.profile, Profile::Balanced);
    let overworld = config.world_rules("minecraft:overworld");
    assert_eq!(overworld.activation.animals, 24);
    assert_eq!(overworld.spawning.monster_cap, VanillaOr::Value(50));
    assert_eq!(overworld.anti_xray.engine_mode, AntiXrayMode::Disabled);
    assert_eq!(overworld.generation.generator, "bukkit:PlotMe");
    let nether = config.world_rules("minecraft:the_nether");
    assert_eq!(nether.distances.view_distance, VanillaOr::Value(6));
    assert_eq!(nether.anti_xray.engine_mode, AntiXrayMode::Hide);
    assert_eq!(
        nether.anti_xray.hidden_blocks,
        vec!["minecraft:copper_ore".to_owned()]
    );
    assert_eq!(config.server.proxy.velocity_secret, "s3cret");
    assert!(!config.server.proxy.online_mode);
    assert_eq!(config.server.worlds.separate_time.get(), Some(false));
    let worlds: Vec<(&str, &str, &str)> = config
        .extra_worlds
        .iter()
        .map(|w| {
            (
                w.name.as_str(),
                w.environment.as_str(),
                w.generator.as_str(),
            )
        })
        .collect();
    assert_eq!(
        worlds,
        [
            ("skylands", "nether", "normal"),
            ("voidw", "normal", "bukkit:VoidWorldGenerator")
        ]
    );
    let migration = migrate(&dir, &config.properties).unwrap();
    let log = migration.log.join("\n");
    assert!(!log.contains("s3cret"), "{log}");
    assert!(log.contains("proxy.velocity-secret = <redacted>"), "{log}");
    assert!(
        log.contains("spigot.yml: 1 setting(s) have no Hybrid equivalent"),
        "{log}"
    );
    assert!(log.contains("seed-village"), "{log}");
    assert!(log.contains("EIGENCRAFT has no equivalent"), "{log}");
    assert!(
        log.contains("Multiverse world gone is not on disk"),
        "{log}"
    );
    // The dimensions of data packs, which the server loads itself, are not reported.
    assert!(!log.contains("town_mine") && !log.contains("cave"), "{log}");
    assert!(dir.join(BACKUP_DIR).join("server.properties").is_file());
    let _ = fs::remove_dir_all(&dir);
}

/// Newer Paper builds move `bukkit.yml` and `spigot.yml` into `config/` and `paper-world.yml`:
/// their settings are taken from there.
#[test]
fn settings_paper_merged_into_its_own_files_are_migrated() {
    let dir = folder("merged");
    write(&dir, "server.properties", "level-name=world\n");
    write(
        &dir,
        PAPER_GLOBAL,
        "_version: 32\nproxies:\n  bungee-cord:\n    enabled: true\n    online-mode: true\n\
         world-generators:\n  world:\n    generator: PlotMe\n",
    );
    write(
        &dir,
        PAPER_WORLD_DEFAULTS,
        "_version: 33\nchunks:\n  simulation-distance: default\n  view-distance: 7\nentities:\n  \
         activation-range:\n    monsters: 24\n    wake-up-inactive:\n      animals-every: 900\n  \
         behavior:\n    merge-radius:\n      experience: -1.0\n      item: 4.5\n  spawning:\n    \
         item-despawn-rate: 4321\n  tracking-range:\n    animal: 60\nfixes:\n  \
         max-tnt-per-tick: 55\ntick-rates:\n  hopper-transfer: 9\n",
    );
    write(
        &dir,
        "world/dimensions/minecraft/the_nether/paper-world.yml",
        "_version: 33\nentities:\n  spawning:\n    item-despawn-rate: 1234\n",
    );
    let config = Config::load(&dir).unwrap();
    assert!(config.server.proxy.bungeecord);
    // A world made here must be readable when the folder goes back to Paper.
    assert_eq!(
        config.server.storage.world_format,
        crate::WorldFormat::Anvil
    );
    let world = config.world_rules("minecraft:overworld");
    assert_eq!(world.generation.generator, "bukkit:PlotMe");
    let text = fs::read_to_string(dir.join(crate::HYBRID_FILE)).unwrap();
    for (path, value) in [
        ("chunks.view-distance", "7"),
        ("entities.activation-range.monsters", "24"),
        (
            "entities.activation-range.wake-up-inactive.animals-every",
            "900",
        ),
        ("entities.behavior.merge-radius.item", "4.5"),
        ("entities.spawning.item-despawn-rate", "4321"),
        ("entities.tracking-range.animal", "60"),
        ("fixes.max-tnt-per-tick", "55"),
        ("tick-rates.hopper-transfer", "9"),
    ] {
        let line = format!("# Migrated from {PAPER_WORLD_DEFAULTS} {path}: {value}.");
        assert!(text.contains(&line), "{line} missing");
    }
    assert!(
        text.contains("the_nether/paper-world.yml entities.spawning.item-despawn-rate: 1234."),
        "{text}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A Spigot folder keeps its Nether and End where Spigot put them, and its extra world folders
/// are found by their files.
#[test]
fn a_spigot_folder_keeps_its_layout_and_worlds() {
    let dir = folder("spigot");
    write(
        &dir,
        SPIGOT_YML,
        "settings:\n  bungeecord: true\nworld-settings:\n  default:\n    view-distance: default\n",
    );
    write(&dir, BUNGEEGUARD, "allowed-tokens:\n- t0ken\n- ''\n");
    write(&dir, "world/level.dat", "");
    write(&dir, "world_nether/level.dat", "");
    write(
        &dir,
        "world_nether/dimensions/minecraft/the_nether/region/r.0.0.mca",
        "",
    );
    write(&dir, "caves/level.dat", "");
    write(
        &dir,
        "caves/dimensions/minecraft/the_nether/region/r.0.0.mca",
        "",
    );
    let properties = ServerProperties::from_map(&std::collections::BTreeMap::default());
    let migration = migrate(&dir, &properties).unwrap();
    let table: toml::Table = migration.toml.parse().unwrap();
    let config = Config::from_parts(properties, table, &EnvOverrides::default()).unwrap();
    assert_eq!(config.profile, Profile::Spigot);
    assert_eq!(config.server.storage.layout, crate::StorageLayout::Spigot);
    assert_eq!(config.extra_worlds.len(), 1);
    assert_eq!(config.extra_worlds[0].name, "caves");
    assert_eq!(config.extra_worlds[0].environment, "nether");
    assert!(config.server.proxy.bungeecord);
    assert!(config.server.proxy.online_mode && config.players_have_accounts());
    assert_eq!(config.server.proxy.bungeeguard_tokens, ["t0ken"]);
    let _ = fs::remove_dir_all(&dir);
}

/// Hybrid's own folder with the `bukkit.yml` the Open Bukkit Layer writes is no Spigot folder: a
/// deleted `hybrid.toml` comes back as the default one and the Nether stays put (#712).
/// A real `CraftBukkit` folder whose Nether is in Vanilla's layout keeps it there too.
#[test]
fn the_layers_bukkit_yml_is_no_spigot_folder_and_dimensions_stay() {
    let dir = folder("own");
    write(
        &dir,
        BUKKIT_YML,
        "# Bukkit's settings file, for plugins that read it. Hybrid's own settings are in\n\
         # server.properties and hybrid.toml.\nsettings:\n  allow-end: true\n",
    );
    write(&dir, "commands.yml", "aliases: {}\n");
    write(
        &dir,
        "world/dimensions/minecraft/the_nether/region/r.0.0.mca",
        "",
    );
    assert!(!is_bukkit_folder(&dir));
    let config = Config::load(&dir).unwrap();
    assert_eq!(config.profile, Profile::default());
    assert_eq!(config.server.storage.layout, crate::StorageLayout::Vanilla);
    assert!(!dir.join(BACKUP_DIR).exists());
    let written = fs::read_to_string(dir.join(crate::HYBRID_FILE)).unwrap();
    assert_eq!(written, crate::default_hybrid_toml());

    write(&dir, BUKKIT_YML, "settings:\n  allow-end: true\n");
    let properties = ServerProperties::from_map(&std::collections::BTreeMap::default());
    let migration = migrate(&dir, &properties).unwrap();
    let table: toml::Table = migration.toml.parse().unwrap();
    let config = Config::from_parts(properties, table, &EnvOverrides::default()).unwrap();
    assert_eq!(config.profile, Profile::Spigot);
    assert_eq!(config.server.storage.layout, crate::StorageLayout::Vanilla);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_vanilla_folder_is_not_migrated() {
    let dir = folder("vanilla");
    write(&dir, "server.properties", "");
    let properties = ServerProperties::from_map(&std::collections::BTreeMap::default());
    assert!(migrate(&dir, &properties).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn new_config_files_are_private_and_existing_ones_keep_their_mode() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = folder("private");
    let mode = |file: &str| fs::metadata(dir.join(file)).unwrap().permissions().mode() & 0o777;
    Config::load(&dir).unwrap();
    assert_eq!(mode(crate::HYBRID_FILE), 0o600);
    assert_eq!(mode(crate::PROPERTIES_FILE), 0o600);
    let existing = dir.join("existing");
    fs::write(&existing, "a").unwrap();
    fs::set_permissions(&existing, fs::Permissions::from_mode(0o640)).unwrap();
    crate::write_private(&existing, "b").unwrap();
    assert_eq!(mode("existing"), 0o640);
    assert_eq!(fs::read_to_string(&existing).unwrap(), "b");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn broken_yaml_is_found_and_valid_files_pass() {
    let valid = [
        "# Bukkit\nsettings:\n  allow-end: true\n  shutdown-message: Server closed\nworlds:\n  world:\n    \
         generator: Terra:OVERWORLD # pack\naliases: now-in-commands.yml\n",
        "_version: 31\nanti-xray:\n  hidden-blocks:\n  - copper_ore\n  - 'gold_ore'\n  empty: []\n  \
         flow: [a, \"b: c\",\n    d]\nmessages:\n  long: <red>first line\n    second line\n  next: \"x: y\"\n  \
         multi: \"one\n    two: three\"\n  block: |\n    a: b\n    \tc\nproxies:\n  velocity:\n    secret: ''\n\
         list:\n- name: a\n  value: 1\n-\n  name: b\nmeta: {}\n\"minecraft:overworld\":\n  x: 1\nkey:\n  \
         just a value\n  going on\n",
        "{}\n",
        "",
    ];
    for text in valid {
        assert_eq!(yaml_error(text), None, "{text}");
    }
    let broken = [
        (
            "settings:\n  allow-end: true\naliases: now-in-commands.yml\n\n  : : [ broken\n\t- yaml\n",
            5,
        ),
        ("settings:\n\tallow-end: true\n", 2),
        ("a: [1, 2\nb: 3\n", 1),
        ("a:\n  b: 1\n  oops\n", 3),
        ("a: {b: 1}}\n", 1),
    ];
    for (text, line) in broken {
        assert_eq!(yaml_error(text).map(|e| e.line), Some(line), "{text}");
    }

    let dir = folder("broken");
    write(&dir, "server.properties", "level-name=world\n");
    write(&dir, BUKKIT_YML, "settings:\n  allow-end: true\n");
    write(&dir, SPIGOT_YML, "settings:\n\tbungeecord: true\n");
    let migration = migrate(
        &dir,
        &ServerProperties::from_map(&std::collections::BTreeMap::default()),
    )
    .unwrap();
    assert!(
        migration
            .log
            .iter()
            .any(|l| l.starts_with("spigot.yml is no valid YAML (line 2: a tab")),
        "{:?}",
        migration.log
    );
    assert_eq!(
        fs::read_to_string(dir.join(SPIGOT_YML)).unwrap(),
        "settings:\n\tbungeecord: true\n"
    );
    let _ = fs::remove_dir_all(dir);
}
