//! Synchronised registry entries that come with their data in the server's format (data pack
//! and plugin entries, overridden built-in ones) down to every client of 1.20.5 and later.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use std::fmt::Write as _;

use hybrid_multiversion::{Accepted, State};
use hybrid_protocol::codec::{write_str, write_varint};
use serde_json::Value;

fn json(path: &str) -> Value {
    let p = hybrid_multiversion::data_paths::file(path);
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn has(list: &Value, name: &str) -> bool {
    list.as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str() == Some(name))
}

/// A `registry_data` body (without packet id) of the server's version.
fn registry_packet(registry: &str, entries: &[(&str, Option<&hybrid_nbt::Tag>)]) -> Vec<u8> {
    let mut b = Vec::new();
    write_str(&mut b, registry);
    write_varint(&mut b, i32::try_from(entries.len()).unwrap());
    for (name, data) in entries {
        write_str(&mut b, name);
        b.push(u8::from(data.is_some()));
        if let Some(d) = data {
            hybrid_nbt::write::write_network(d, &mut b).unwrap();
        }
    }
    b
}

/// The entries of a `registry_data` packet (with id) a client got, with their data.
fn registry_entries(body: &[u8]) -> Vec<(String, Option<hybrid_nbt::Tag>)> {
    let mut r = hybrid_protocol::codec::Reader::new(body);
    r.varint().unwrap();
    r.string(256).unwrap();
    let n = r.varint().unwrap();
    (0..n)
        .map(|_| {
            let name = r.string(256).unwrap().to_owned();
            let data = (r.u8().unwrap() != 0).then(|| {
                let mut rest = r.rest();
                let before = rest.len();
                let mut budget = hybrid_nbt::Budget::new(
                    hybrid_nbt::read::NETWORK_QUOTA,
                    hybrid_nbt::read::MAX_DEPTH,
                );
                let tag = hybrid_nbt::read::read_network(&mut rest, &mut budget).unwrap();
                r.skip(before - rest.len()).unwrap();
                tag.unwrap()
            });
            (name, data)
        })
        .collect()
}

/// Registry entries with their data in the server's format (a data pack's biome, an
/// overridden dimension type, a custom enchantment) reach every client in a form it reads:
/// attributes it lacks left out, the older fields before 1.21.11, unreadable entries by name.
#[test]
fn data_pack_entries_down_every_version() {
    // A plugin's biome as a 26.1 client reported it (#1886).
    let biome = hybrid_nbt::snbt::parse(
        r##"{attributes:{"minecraft:audio/background_music":{default:{max_delay:12000,min_delay:3000,sound:"minecraft:music.overworld.lush_caves"}},"minecraft:gameplay/natural_mob_spawns":{argument:{spawn_costs:{},spawns_by_category:{}},modifier:"overlay"},"minecraft:visual/ambient_particles":{argument:[{particle:{type:"minecraft:end_rod"},probability:8.0E-4d}],modifier:"append"},"minecraft:visual/fog_color":"#c8f5ee","minecraft:visual/sky_color":"#5ed8cb","minecraft:visual/water_fog_color":"#2c8f9c"},carvers:[],downfall:0.4d,effects:{foliage_color:"#e6fbff",grass_color:"#8ff0dc",water_color:"#46c6d4"},features:[],has_precipitation:0b,temperature:0.7d}"##,
    )
    .unwrap();
    let dimension = hybrid_nbt::snbt::parse(
        r##"{ambient_light:0.0f,attributes:{"minecraft:gameplay/bed_rule":{can_set_spawn:"always",can_sleep:"when_dark"},"minecraft:gameplay/nether_portal_spawns_piglin":1b,"minecraft:gameplay/straw_bed_rule":{can_set_spawn:"never",can_sleep:"when_dark",destroy_on_leave:1b},"minecraft:visual/cloud_height":192.33f,"minecraft:visual/has_sky_occluder":1b,"minecraft:visual/sky_color":"#78a7ff"},coordinate_scale:1.0d,default_clock:"minecraft:overworld",has_ceiling:0b,has_ender_dragon_fight:0b,has_skylight:1b,height:512,infiniburn:"#minecraft:infiniburn_overworld",logical_height:512,min_y:-64,monster_spawn_block_light_limit:0,monster_spawn_light_level:0,timelines:"#minecraft:in_overworld"}"##,
    )
    .unwrap();
    let enchantment = hybrid_nbt::snbt::parse(
        r##"{anvil_cost:1,description:"x",effects:{},max_cost:{base:1,per_level_above_first:1},max_level:1,min_cost:{base:1,per_level_above_first:1},slots:["any"],supported_items:"#minecraft:enchantable/armor",weight:1}"##,
    )
    .unwrap();
    let new_packets = json("data/vanilla/packets.json");
    let id = new_packets["configuration"]["clientbound"]
        .as_array()
        .unwrap()
        .iter()
        .position(|p| p.as_str() == Some("minecraft:registry_data"))
        .map(|p| i32::try_from(p).unwrap())
        .unwrap();
    for version in hybrid_multiversion::SUPPORTED {
        let protocol = version.protocol;
        if protocol < 766 {
            continue; // Before 1.20.5 the registries are built in (one codec, no entry data).
        }
        let dir = version.id;
        let old = json(&format!("data/multiversion/{dir}/registries.json"));
        let (_, mut c) = Accepted::all()
            .adapter(protocol, State::Configuration)
            .expect("supported")
            .split();
        let attrs = &old["minecraft:environment_attribute"]["entries"];
        let mut cb = |body: &[u8]| c.translate(body).unwrap().map(<[u8]>::to_vec);

        let got = cb(&body(
            id,
            &registry_packet(
                "minecraft:worldgen/biome",
                &[
                    ("minecraft:plains", None),
                    ("thesift:bulb_forest", Some(&biome)),
                ],
            ),
        ))
        .unwrap();
        let got = registry_entries(&got);
        assert_eq!(got.len(), 2, "biomes for {dir}");
        assert_eq!(
            got[0],
            ("minecraft:plains".to_owned(), None),
            "plains for {dir}"
        );
        check_biome(protocol, dir, attrs, got[1].1.as_ref().expect("biome data"));

        let got = cb(&body(
            id,
            &registry_packet(
                "minecraft:dimension_type",
                &[("minecraft:overworld", Some(&dimension))],
            ),
        ))
        .unwrap();
        let got = registry_entries(&got);
        check_dimension(
            protocol,
            dir,
            attrs,
            got[0].1.as_ref().expect("dimension data"),
        );

        if protocol >= 767 {
            let got = cb(&body(
                id,
                &registry_packet(
                    "minecraft:enchantment",
                    &[
                        ("minecraft:protection", Some(&enchantment)),
                        ("pack:custom", Some(&enchantment)),
                    ],
                ),
            ))
            .unwrap();
            let got = registry_entries(&got);
            if protocol >= 778 {
                assert_eq!(got.len(), 2, "{dir}");
            } else {
                // By name (built in) or not at all.
                assert_eq!(
                    got,
                    vec![("minecraft:protection".to_owned(), None)],
                    "{dir}"
                );
            }
        }
    }
}

fn body(id: i32, fields: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    write_varint(&mut b, id);
    b.extend_from_slice(fields);
    b
}

/// What a client of `protocol` gets of the biome of the test above.
fn check_biome(protocol: i32, dir: &str, attrs: &Value, data: &hybrid_nbt::Tag) {
    use hybrid_nbt::{Compound, Tag};
    let compound = |t: &Tag| t.as_compound().unwrap().clone();
    let get = |c: &Compound, k: &str| c.get(k).cloned();
    let b = compound(data);
    if protocol >= 774 {
        let a = compound(&b.get("attributes").unwrap().clone());
        for (name, _) in a.iter() {
            assert!(has(attrs, name), "{name} unknown to {dir}");
        }
        let particles = a.get("minecraft:visual/ambient_particles").unwrap();
        if protocol < 777 {
            assert!(matches!(particles, Tag::List(_)), "particles for {dir}");
        }
        assert_eq!(
            get(&compound(&b.get("effects").unwrap().clone()), "water_color"),
            Some(Tag::String("#46c6d4".into())),
            "{dir}"
        );
    } else {
        assert!(b.get("attributes").is_none(), "{dir}");
        let e = compound(b.get("effects").unwrap());
        assert_eq!(get(&e, "sky_color"), Some(Tag::Int(0x5ed8cb)), "{dir}");
        assert_eq!(get(&e, "fog_color"), Some(Tag::Int(0xc8f5ee)), "{dir}");
        assert_eq!(
            get(&e, "water_fog_color"),
            Some(Tag::Int(0x2c8f9c)),
            "{dir}"
        );
        assert_eq!(get(&e, "water_color"), Some(Tag::Int(0x46c6d4)), "{dir}");
        assert_eq!(get(&e, "grass_color"), Some(Tag::Int(0x8ff0dc)), "{dir}");
        let p = compound(e.get("particle").unwrap());
        assert_eq!(
            get(&compound(p.get("options").unwrap()), "type"),
            Some(Tag::String("minecraft:end_rod".into())),
            "{dir}"
        );
        let music = e.get("music").unwrap();
        let track = match music {
            Tag::List(l) if protocol >= 769 => compound(compound(&l.0[0]).get("data").unwrap()),
            Tag::Compound(m) if protocol < 769 => m.clone(),
            other => panic!("music {other:?} for {dir}"),
        };
        assert_eq!(
            get(&track, "replace_current_music"),
            Some(Tag::Byte(0)),
            "{dir}"
        );
    }
}

/// What a client of `protocol` gets of the dimension type of the test above.
fn check_dimension(protocol: i32, dir: &str, attrs: &Value, data: &hybrid_nbt::Tag) {
    use hybrid_nbt::{Compound, Tag};
    let compound = |t: &Tag| t.as_compound().unwrap().clone();
    let get = |c: &Compound, k: &str| c.get(k).cloned();
    let d = compound(data);
    assert_eq!(get(&d, "height"), Some(Tag::Int(512)), "{dir}");
    if protocol >= 774 {
        let a = compound(d.get("attributes").unwrap());
        for (name, _) in a.iter() {
            assert!(has(attrs, name), "{name} unknown to {dir}");
        }
    } else {
        assert!(d.get("attributes").is_none(), "{dir}");
        assert_eq!(
            get(&d, "effects"),
            Some(Tag::String("minecraft:overworld".into()))
        );
        for (k, v) in [
            ("natural", 1),
            ("bed_works", 1),
            ("ultrawarm", 0),
            ("has_raids", 1),
        ] {
            assert_eq!(get(&d, k), Some(Tag::Byte(v)), "{k} for {dir}");
        }
        assert!(d.get("timelines").is_none(), "{dir}");
    }
}

/// A `select_known_packs` body (without packet id).
fn packs(list: &[(&str, &str)]) -> Vec<u8> {
    let mut b = Vec::new();
    write_varint(&mut b, i32::try_from(list.len()).unwrap());
    for (id, version) in list {
        for s in ["minecraft", id, version] {
            write_str(&mut b, s);
        }
    }
    b
}

/// Like Vanilla, a client that does not confirm its core pack (a bot) gets every entry of every
/// synchronised registry with the data of its own version; a client that confirms it gets them
/// by name.
#[test]
fn every_entry_has_data_without_the_core_pack() {
    let packet_id = |packets: &Value, dir: &str, name: &str| {
        packets["configuration"][dir]
            .as_array()
            .unwrap()
            .iter()
            .position(|p| p.as_str() == Some(name))
            .map(|p| i32::try_from(p).unwrap())
            .unwrap()
    };
    let new = json("data/vanilla/packets.json");
    let server = json("data/multiversion/26.4/synchronized.json");
    let current = hybrid_multiversion::generated::v26_4::NEXT_ID;
    // The server also offers a feature pack: older clients cannot confirm it.
    let offered = packs(&[("core", current), ("trade_rebalance", current)]);
    for version in hybrid_multiversion::SUPPORTED {
        let (protocol, dir) = (version.protocol, version.id);
        if protocol < 766 {
            continue; // Gets its built-in data in any case.
        }
        let old = json(&format!("data/multiversion/{dir}/packets.json"));
        let data = json(&format!("data/multiversion/{dir}/network_data.json"));
        let answers = [
            (packs(&[]), true),
            (packs(&[("core", "1.0")]), true),
            (packs(&[("core", version.names[0])]), false),
        ];
        for (answer, unconfirmed) in answers {
            let (mut sb, mut cb) = Accepted::all()
                .adapter(protocol, State::Configuration)
                .expect("supported")
                .split();
            let id = packet_id(&new, "clientbound", "minecraft:select_known_packs");
            cb.translate(&body(id, &offered)).unwrap().unwrap();
            let id = packet_id(&old, "serverbound", "minecraft:select_known_packs");
            let got = sb.translate(&body(id, &answer)).unwrap().unwrap().to_vec();
            let id = packet_id(&new, "serverbound", "minecraft:select_known_packs");
            let expected = if unconfirmed {
                body(id, &offered)
            } else {
                body(id, &packs(&[("core", current)]))
            };
            assert_eq!(got, expected, "answer of {dir}");

            let id = packet_id(&new, "clientbound", "minecraft:registry_data");
            let mut seen = 0;
            for (registry, names) in server.as_object().unwrap() {
                let names: Vec<(&str, Option<&hybrid_nbt::Tag>)> = names
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| (n.as_str().unwrap(), None))
                    .collect();
                let packet = body(id, &registry_packet(registry, &names));
                let Some(got) = cb.translate(&packet).unwrap() else {
                    assert!(data.get(registry).is_none(), "{registry} for {dir}");
                    continue;
                };
                for (name, tag) in registry_entries(got) {
                    seen += 1;
                    let Some(tag) = tag else {
                        assert!(!unconfirmed, "{registry} {name} without data for {dir}");
                        continue;
                    };
                    assert!(unconfirmed, "{registry} {name} with data for {dir}");
                    let mut nbt = Vec::new();
                    hybrid_nbt::write::write_network(&tag, &mut nbt).unwrap();
                    let hex = nbt.iter().fold(String::new(), |mut hex, b| {
                        write!(hex, "{b:02x}").unwrap();
                        hex
                    });
                    assert_eq!(
                        Some(hex.as_str()),
                        data[registry][&name].as_str(),
                        "{registry} {name} for {dir}"
                    );
                }
            }
            assert!(seen > 150, "{seen} entries for {dir}");
        }
    }
}
