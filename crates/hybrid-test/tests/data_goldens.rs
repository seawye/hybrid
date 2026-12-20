//! Data parity with Vanilla: the generated tables and the loaded Vanilla data pack against what
//! Vanilla holds in memory (recorded by `tools/extractor/.../golden/data/*Goldens.java`).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use serde_json::Value;
use hybrid_data::block::{BLOCKS, BlockId, BlockState};
use hybrid_data::item::{ITEMS, ItemId, Rarity};
use hybrid_data::packets;
use hybrid_data::registry::{ALL, Registry};
use hybrid_datapack::LoadedPacks;
use hybrid_test::golden::{data, lines_hash, workspace_root};
use hybrid_test::world::state_name;

fn golden(name: &str) -> serde_json::Map<String, Value> {
    match data(name) {
        Ok(Value::Object(m)) => m,
        Ok(_) => panic!("golden {name} is not an object"),
        Err(e) => panic!("{e}"),
    }
}

fn assert_none(errors: &[String]) {
    assert!(
        errors.is_empty(),
        "{} differences:\n  {}",
        errors.len(),
        errors.join("\n  ")
    );
}

/// Compares the key sets of a golden and of Hybrid.
fn same_keys<'a>(
    what: &str,
    golden: impl Iterator<Item = &'a String>,
    ours: impl Iterator<Item = &'a str>,
    errors: &mut Vec<String>,
) {
    let g: BTreeSet<&str> = golden.map(String::as_str).collect();
    let o: BTreeSet<&str> = ours.collect();
    for missing in g.difference(&o) {
        errors.push(format!("{what} {missing}: missing in Hybrid"));
    }
    for extra in o.difference(&g) {
        errors.push(format!("{what} {extra}: not in Vanilla"));
    }
}

#[test]
fn registries() {
    let golden = golden("registries");
    let mut errors = Vec::new();
    same_keys(
        "registry",
        golden.keys(),
        ALL.iter().map(|r| r.name),
        &mut errors,
    );
    for (name, g) in &golden {
        let Some(r) = Registry::by_name(name) else {
            continue;
        };
        if g["id"].as_u64() != Some(u64::from(r.protocol_id)) {
            errors.push(format!(
                "{name}: id {}, expected {}",
                r.protocol_id, g["id"]
            ));
        }
        if g["default"].as_str() != r.default {
            errors.push(format!(
                "{name}: default {:?}, expected {}",
                r.default, g["default"]
            ));
        }
        let hash = lines_hash(r.entries.iter().copied());
        if g["count"].as_u64() != Some(r.len() as u64) || g["hash"].as_str() != Some(&hash) {
            errors.push(format!(
                "{name}: {} entries (hash {hash}), expected {} ({})",
                r.len(),
                g["count"],
                g["hash"]
            ));
        }
    }
    assert_none(&errors);
}

#[test]
fn block_states() {
    let golden = golden("block_states");
    let mut errors = Vec::new();
    same_keys(
        "block",
        golden.keys(),
        BLOCKS.iter().map(|b| b.name),
        &mut errors,
    );
    for (name, g) in &golden {
        let Some(block) = BlockId::by_name(name) else {
            continue;
        };
        let info = block.info();
        let names: Vec<String> = (info.first_state..info.first_state + info.state_count)
            .map(|id| state_name(BlockState(id)))
            .collect();
        let hash = lines_hash(names.iter().map(String::as_str));
        let ours = (
            u64::from(info.first_state),
            u64::from(info.state_count),
            u64::from(info.default_state),
        );
        let theirs = (
            g["first"].as_u64().unwrap_or(u64::MAX),
            g["count"].as_u64().unwrap_or(u64::MAX),
            g["default"].as_u64().unwrap_or(u64::MAX),
        );
        if ours != theirs || g["hash"].as_str() != Some(&hash) {
            errors.push(format!(
                "{name}: (first, count, default) {ours:?} hash {hash}, expected {theirs:?} {}",
                g["hash"]
            ));
        }
    }
    assert_none(&errors);
}

#[test]
fn items() {
    let golden = golden("items");
    let mut errors = Vec::new();
    same_keys(
        "item",
        golden.keys(),
        ITEMS.iter().map(|i| i.name),
        &mut errors,
    );
    for (name, g) in &golden {
        let Some(item) = ItemId::by_name(name) else {
            continue;
        };
        let info = item.info();
        let rarity = match info.rarity {
            Rarity::Common => "common",
            Rarity::Uncommon => "uncommon",
            Rarity::Rare => "rare",
            Rarity::Epic => "epic",
        };
        let block = item.block().map_or("", BlockId::name);
        let ours = serde_json::json!([info.max_stack_size, info.max_damage, rarity, block]);
        if &ours != g {
            errors.push(format!("{name}: {ours}, expected {g}"));
        }
    }
    assert_none(&errors);
}

/// Installs the dynamic registries of the Vanilla data pack like a server at start.
fn install_registries() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let packs = packs();
        let mut info = hybrid_protocol::item::RegistryInfo::default();
        for r in packs.registries() {
            info.sizes.insert(r.name.to_owned(), r.entries().len());
            info.names.insert(
                r.name.to_owned(),
                r.entries().iter().map(|e| e.id.clone()).collect(),
            );
        }
        for registry in packs.tagged_registries() {
            let tags = packs
                .tags(registry)
                .map(|t| t.keys().cloned().collect())
                .unwrap_or_default();
            info.tags.insert(registry.to_owned(), tags);
        }
        hybrid_protocol::item::install_registries(info);
    });
}

/// Component hashes (`HashedPatchMap`) of every default component of every item and of sample
/// values against Vanilla's `HashOps`.
#[test]
fn component_hashes() {
    use hybrid_protocol::components_nbt::{self as conv, hash, is_transient};
    use hybrid_protocol::item::InstalledRegistries;
    install_registries();
    let golden = golden("component_hashes");
    let mut errors = Vec::new();

    let mut lines = std::collections::BTreeMap::<&str, Vec<String>>::new();
    for (item, info) in ITEMS.iter().enumerate() {
        let item = u16::try_from(item).expect("item id");
        for t in 0..hybrid_protocol::components::TYPE_COUNT {
            let t = u16::try_from(t).expect("component type");
            if is_transient(t) {
                continue;
            }
            let Some(value) = hybrid_protocol::item_defaults::default_component(item, t) else {
                continue;
            };
            let name = conv::type_name(t).expect("component type name");
            match hash(t, &value, &InstalledRegistries) {
                Ok(h) => lines
                    .entry(name)
                    .or_default()
                    .push(format!("{} {h}", info.name)),
                Err(e) => errors.push(format!("{} {name}: {e}", info.name)),
            }
        }
    }
    let defaults = golden["defaults"].as_object().expect("defaults");
    same_keys(
        "default component type",
        defaults.keys(),
        lines.keys().copied(),
        &mut errors,
    );
    for (name, ours) in &lines {
        let Some(g) = defaults.get(*name) else {
            continue;
        };
        let hash = lines_hash(ours.iter().map(String::as_str));
        if g["count"] != ours.len() || g["hash"] != hash.as_str() {
            errors.push(format!(
                "defaults {name}: {} values hash {hash}, expected {g}; first: {:?}",
                ours.len(),
                ours.first()
            ));
        }
    }

    for sample in golden["samples"].as_array().expect("samples") {
        let (Some(name), Some(snbt), Some(expected)) =
            (sample[0].as_str(), sample[1].as_str(), sample[2].as_i64())
        else {
            panic!("bad sample {sample}");
        };
        let t = conv::type_by_name(name).expect("component type");
        let tag = hybrid_nbt::snbt::parse(snbt).expect("sample SNBT");
        let ours = conv::from_nbt(t, &tag, &InstalledRegistries)
            .map_err(|e| e.to_string())
            .and_then(|wire| hash(t, &wire, &InstalledRegistries).map_err(|e| e.to_string()));
        if ours != Ok(i32::try_from(expected).expect("int hash")) {
            errors.push(format!("{name} {snbt}: {ours:?}, expected {expected}"));
        }
    }
    assert_none(&errors);
}

/// Component values on the wire against Vanilla's stream codecs: every default component of
/// every item and sample values (from SNBT) encode to Vanilla's bytes, and the server's own
/// decoder measures and accepts Vanilla's bytes exactly. A difference ends the client's
/// connection when such a value goes out in an item stack ("Failed to decode packet").
#[test]
fn component_wire() {
    use hybrid_protocol::components::{validate, value_len};
    use hybrid_protocol::components_nbt::{self as conv, is_transient};
    use hybrid_protocol::item::InstalledRegistries;
    install_registries();
    let golden = golden("component_wire");
    let mut errors = Vec::new();
    let decodes = |t: u16, v: &[u8]| -> Result<(), String> {
        let len = value_len(t, v).map_err(|e| e.to_string())?;
        if len != v.len() {
            return Err(format!("measured {len} of {} bytes", v.len()));
        }
        validate(t, v, &InstalledRegistries).map_err(|e| e.to_string())
    };

    let mut lines = std::collections::BTreeMap::<&str, Vec<String>>::new();
    let mut values = std::collections::BTreeMap::<&str, BTreeSet<String>>::new();
    for (item, info) in ITEMS.iter().enumerate() {
        let item = u16::try_from(item).expect("item id");
        for t in 0..hybrid_protocol::components::TYPE_COUNT {
            let t = u16::try_from(t).expect("component type");
            if is_transient(t) {
                continue;
            }
            let Some(value) = hybrid_protocol::item_defaults::default_component(item, t) else {
                continue;
            };
            let name = conv::type_name(t).expect("component type name");
            lines
                .entry(name)
                .or_default()
                .push(format!("{} {}", info.name, hex(&value)));
            values.entry(name).or_default().insert(hex(&value));
        }
    }
    let defaults = golden["defaults"].as_object().expect("defaults");
    same_keys(
        "default component type",
        defaults.keys(),
        lines.keys().copied(),
        &mut errors,
    );
    for (name, ours) in &lines {
        let Some(g) = defaults.get(*name) else {
            continue;
        };
        let t = conv::type_by_name(name).expect("component type");
        let expected: Vec<&str> = g["values"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        for v in &expected {
            if let Err(e) = decodes(t, &unhex(v)) {
                errors.push(format!("{name}: Vanilla's {v} does not decode: {e}"));
            }
        }
        let hash = lines_hash(ours.iter().map(String::as_str));
        if g["count"] != ours.len() || g["hash"] != hash.as_str() {
            let unknown: Vec<&String> = values[name]
                .iter()
                .filter(|v| !expected.is_empty() && !expected.contains(&v.as_str()))
                .collect();
            errors.push(format!(
                "defaults {name}: {} values hash {hash}, expected {g}; ours not in Vanilla: \
                 {unknown:?}; first: {:?}",
                ours.len(),
                ours.first()
            ));
        }
    }

    for sample in golden["samples"].as_array().expect("samples") {
        let (Some(name), Some(snbt), Some(expected)) =
            (sample[0].as_str(), sample[1].as_str(), sample[2].as_str())
        else {
            panic!("bad sample {sample}");
        };
        let t = conv::type_by_name(name).expect("component type");
        let tag = hybrid_nbt::snbt::parse(snbt).expect("sample SNBT");
        match conv::from_nbt(t, &tag, &InstalledRegistries) {
            Ok(wire) if hex(&wire) == expected => {}
            // Vanilla rewrites these values (text components to their shortest form, maps and
            // compounds in hash order; its NBT parser drops `hidden_effect`):
            // the bytes differ, the client decodes both.
            Ok(wire) if loose(name, snbt) => {
                if let Err(e) = decodes(t, &wire) {
                    errors.push(format!(
                        "{name} {snbt}: {} does not decode: {e}",
                        hex(&wire)
                    ));
                }
            }
            Ok(wire) => errors.push(format!(
                "{name} {snbt}: {}, expected {expected}",
                hex(&wire)
            )),
            Err(e) => errors.push(format!("{name} {snbt}: {e}, expected {expected}")),
        }
        if let Err(e) = decodes(t, &unhex(expected)) {
            errors.push(format!(
                "{name} {snbt}: Vanilla's {expected} does not decode: {e}"
            ));
        }
    }
    assert_none(&errors);
}

fn hex(v: &[u8]) -> String {
    use std::fmt::Write as _;
    v.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2).expect("hex"), 16).expect("hex"))
        .collect()
}

/// Samples of [`component_wire`] whose bytes Vanilla writes differently but equivalently.
fn loose(name: &str, snbt: &str) -> bool {
    matches!(
        name,
        "minecraft:custom_name"
            | "minecraft:item_name"
            | "minecraft:lore"
            | "minecraft:block_state"
            | "minecraft:map_decorations"
            | "minecraft:container_loot"
            | "minecraft:enchantments"
    ) || (name == "minecraft:potion_contents" && snbt.contains("hidden_effect"))
}

/// Values the client decodes with persistent codecs from NBT (component predicates, `lock`,
/// `show_item` components): accepted exactly when Vanilla's codec accepts them.
#[test]
fn predicate_checks() {
    use hybrid_protocol::components_nbt as conv;
    use hybrid_protocol::item::InstalledRegistries;
    install_registries();
    let Ok(Value::Array(cases)) = data("predicate_checks") else {
        panic!("golden predicate_checks is not an array");
    };
    let mut errors = Vec::new();
    for case in &cases {
        let (Some(kind), Some(snbt), Some(accepted)) =
            (case[0].as_str(), case[1].as_str(), case[2].as_bool())
        else {
            panic!("bad case {case}");
        };
        let tag = hybrid_nbt::snbt::parse(snbt).expect("case SNBT");
        let ours = match kind {
            "predicates" => conv::check_predicates(&tag, &InstalledRegistries),
            "item" => conv::check_item_predicate(&tag, &InstalledRegistries),
            "patch" => conv::check_patch(&tag, &InstalledRegistries),
            _ => panic!("unknown kind {kind}"),
        };
        if ours.is_ok() != accepted {
            errors.push(format!(
                "{kind} {snbt}: {ours:?}, Vanilla accepts: {accepted}"
            ));
        }
    }
    assert_none(&errors);
}

#[test]
fn packet_ids() {
    let golden = golden("packets");
    let ours: [(&str, &str, &[&str]); 9] = [
        (
            "handshake",
            "serverbound",
            &packets::handshake::serverbound::NAMES,
        ),
        (
            "status",
            "clientbound",
            &packets::status::clientbound::NAMES,
        ),
        (
            "status",
            "serverbound",
            &packets::status::serverbound::NAMES,
        ),
        ("login", "clientbound", &packets::login::clientbound::NAMES),
        ("login", "serverbound", &packets::login::serverbound::NAMES),
        (
            "configuration",
            "clientbound",
            &packets::configuration::clientbound::NAMES,
        ),
        (
            "configuration",
            "serverbound",
            &packets::configuration::serverbound::NAMES,
        ),
        ("play", "clientbound", &packets::play::clientbound::NAMES),
        ("play", "serverbound", &packets::play::serverbound::NAMES),
    ];
    let mut errors = Vec::new();
    let golden_count: usize = golden
        .values()
        .filter_map(Value::as_object)
        .map(serde_json::Map::len)
        .sum();
    if golden_count != ours.len() {
        errors.push(format!(
            "Vanilla has {golden_count} state/direction pairs, Hybrid {}",
            ours.len()
        ));
    }
    for (state, dir, names) in ours {
        let expected: Vec<&str> = golden
            .get(state)
            .and_then(|s| s.get(dir))
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if expected != names {
            for i in 0..expected.len().max(names.len()) {
                let (e, o) = (expected.get(i), names.get(i));
                if e != o {
                    errors.push(format!("{state} {dir} id {i}: {o:?}, expected {e:?}"));
                }
            }
        }
    }
    assert_none(&errors);
}

/// The Vanilla data pack, extracted from the pinned jar into `$HYBRID_CACHE` (default
/// `<workspace>/target/vanilla-cache`); `$HYBRID_SERVER_JAR` points at a local jar.
fn packs() -> &'static LoadedPacks {
    static PACKS: OnceLock<LoadedPacks> = OnceLock::new();
    PACKS.get_or_init(|| {
        let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
            || workspace_root().join("target/vanilla-cache"),
            PathBuf::from,
        );
        let jar = std::env::var_os("HYBRID_SERVER_JAR").map(PathBuf::from);
        let pack = hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
            .expect("Vanilla data pack (set HYBRID_SERVER_JAR for an offline copy)");
        hybrid_datapack::load(&[pack.as_path()]).expect("load Vanilla data pack")
    })
}

#[test]
fn data_pack() {
    let golden = golden("data_pack");
    let packs = packs();
    let mut errors = Vec::new();

    let registries = golden["registries"].as_object().expect("registries");
    for (name, g) in registries {
        let Some(r) = packs.registry(name) else {
            errors.push(format!("registry {name}: not loaded"));
            continue;
        };
        let hash = lines_hash(r.entries().iter().map(|e| e.id.as_str()));
        if g["count"].as_u64() != Some(r.entries().len() as u64)
            || g["hash"].as_str() != Some(&hash)
        {
            errors.push(format!(
                "registry {name}: {} entries (hash {hash}), expected {} ({})",
                r.entries().len(),
                g["count"],
                g["hash"]
            ));
        }
    }

    let tags = golden["tags"].as_object().expect("tags");
    same_keys(
        "tagged registry",
        tags.keys(),
        packs.tagged_registries(),
        &mut errors,
    );
    for (registry, g) in tags {
        let Some(ours) = packs.tags(registry) else {
            continue;
        };
        let lines: Vec<String> = ours
            .iter()
            .map(|(tag, entries)| {
                let mut line = tag.clone();
                for e in entries {
                    line.push(' ');
                    line.push_str(e);
                }
                line
            })
            .collect();
        let hash = lines_hash(lines.iter().map(String::as_str));
        if g["count"].as_u64() != Some(ours.len() as u64) || g["hash"].as_str() != Some(&hash) {
            errors.push(format!(
                "tags of {registry}: {} tags (hash {hash}), expected {} ({})",
                ours.len(),
                g["count"],
                g["hash"]
            ));
        }
    }
    assert_none(&errors);
}

/// The plugin SDK's names (`crates/hybrid-keys/names.txt`) are those of the pinned version:
/// `cargo xtask keys` writes them.
#[test]
fn plugin_sdk_names_are_current() {
    use hybrid_datagen::codegen::names::{Names, keys_file};
    let path = workspace_root().join("crates/hybrid-keys/names.txt");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let names = Names::read(std::path::Path::new(hybrid_data::VANILLA_DATA_DIR))
        .unwrap_or_else(|e| panic!("{e}"));
    let new = keys_file(&names, hybrid_data::version::VERSION_ID, &old)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        new == old,
        "{} is not the pinned version's: run `cargo xtask keys`",
        path.display()
    );
}
