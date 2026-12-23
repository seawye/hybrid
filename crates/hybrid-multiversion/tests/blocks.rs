//! Block states and block entities down every supported version: each state of the server
//! reaches a client as the same block with the same property values where it has them, and
//! beds keep the block entity the clients before 26.2 need to draw them.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use hybrid_base::jcast;
use hybrid_multiversion::{Accepted, ClientboundHalf, StandIns, State, data_paths};
use hybrid_protocol::codec::{Reader, write_varint};
use serde_json::Value;

fn json(path: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(data_paths::file(path)).unwrap()).unwrap()
}

fn varint(v: i32) -> Vec<u8> {
    let mut b = Vec::new();
    write_varint(&mut b, v);
    b
}

/// A version's block entity types and the client half of its adapter.
struct Client {
    block_entities: Vec<String>,
    /// The server's clientbound play packets.
    packets: Vec<String>,
    half: ClientboundHalf,
}

impl Client {
    fn new(id: &str, protocol: i32) -> Self {
        Self::with(id, protocol, &Accepted::all())
    }

    fn with(id: &str, protocol: i32, accepted: &Accepted) -> Self {
        let registries = json(&format!("data/multiversion/{id}/registries.json"));
        Self {
            block_entities: registries["minecraft:block_entity_type"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e.as_str().unwrap().to_owned())
                .collect(),
            packets: json("data/vanilla/packets.json")["play"]["clientbound"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap().to_owned())
                .collect(),
            half: accepted
                .adapter(protocol, State::Play)
                .expect("supported")
                .split()
                .1,
        }
    }

    /// Translates a clientbound play packet of the server's version.
    fn send(&mut self, name: &str, fields: &[u8]) -> Vec<u8> {
        let name = format!("minecraft:{name}");
        let id = self.packets.iter().position(|p| *p == name).unwrap();
        let mut body = varint(i32::try_from(id).unwrap());
        body.extend_from_slice(fields);
        self.half
            .translate(&body)
            .expect("translates")
            .expect("sent")
            .to_vec()
    }
}
/// A block of `blocks.json`: name, first state and its properties' values.
struct BlockStates {
    name: String,
    first: i32,
    properties: Vec<(String, Vec<String>)>,
}

impl BlockStates {
    fn load(path: &str) -> Vec<Self> {
        json(path)
            .as_array()
            .unwrap()
            .iter()
            .map(|b| Self {
                name: b["name"].as_str().unwrap().to_owned(),
                first: i32::try_from(b["first_state"].as_i64().unwrap()).unwrap(),
                properties: b["properties"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        let values = p["values"].as_array().unwrap();
                        (
                            p["name"].as_str().unwrap().to_owned(),
                            values
                                .iter()
                                .map(|v| v.as_str().unwrap().to_owned())
                                .collect(),
                        )
                    })
                    .collect(),
            })
            .collect()
    }

    fn count(&self) -> i32 {
        self.properties
            .iter()
            .map(|p| i32::try_from(p.1.len()).unwrap())
            .product()
    }

    /// The block of a state and the state's property values.
    fn of(blocks: &[Self], state: i32) -> Option<(&Self, Vec<(&str, &str)>)> {
        let b = blocks
            .iter()
            .find(|b| state >= b.first && state < b.first + b.count())?;
        let mut stride = b.count();
        let offset = state - b.first;
        let values = b
            .properties
            .iter()
            .map(|(name, values)| {
                stride /= i32::try_from(values.len()).unwrap();
                (
                    name.as_str(),
                    values[usize::try_from(offset / stride).unwrap() % values.len()].as_str(),
                )
            })
            .collect();
        Some((b, values))
    }
}

/// Every block state of the server reaches every supported version as a state of the same
/// block with the same property values where the version has the block (else a stand-in it
/// has), in `block_update`.
#[test]
fn every_block_state_reaches_every_version() {
    let new = BlockStates::load("data/vanilla/blocks.json");
    let total: i32 = new.iter().map(BlockStates::count).sum();
    let mut wrong = Vec::new();
    for v in hybrid_multiversion::SUPPORTED {
        let mut client = Client::new(v.id, v.protocol);
        let old = BlockStates::load(&format!("data/multiversion/{}/blocks.json", v.id));
        for state in 0..total {
            let mut fields = 7i64.to_be_bytes().to_vec();
            fields.extend(varint(state));
            let out = client.send("block_update", &fields);
            let mut r = Reader::new(&out);
            r.varint().unwrap();
            r.skip(8).unwrap();
            let sent = r.varint().unwrap();
            let (block, values) = BlockStates::of(&new, state).unwrap();
            let Some((got, got_values)) = BlockStates::of(&old, sent) else {
                wrong.push(format!("{}: {} → unknown state {sent}", v.id, block.name));
                continue;
            };
            // Property values the version knows stay; others become the block's default.
            let kept = |(name, value): &(&str, &str)| {
                got.properties
                    .iter()
                    .any(|(n, vs)| n == name && vs.iter().any(|v| v == value))
                    && !got_values.contains(&(*name, *value))
            };
            if old.iter().any(|b| b.name == block.name)
                && (got.name != block.name || values.iter().any(kept))
            {
                wrong.push(format!(
                    "{}: {} {values:?} → {} {got_values:?}",
                    v.id, block.name, got.name
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} states shown wrong:\n{}",
        wrong.len(),
        wrong
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// No block or item an older version lacks shows as stone for want of a stand-in, and stand-ins
/// keep the shape: icicles reach 26.3 and 26.2 as pointed dripstone of the same thickness and
/// direction.
#[test]
fn missing_blocks_keep_their_shape() {
    assert!(
        hybrid_multiversion::generated::WITHOUT_STAND_IN.is_empty(),
        "shown as stone, add stand-ins in hybrid-datagen multiversion.rs: {:?}",
        hybrid_multiversion::generated::WITHOUT_STAND_IN
    );
    let new = BlockStates::load("data/vanilla/blocks.json");
    let icicle = new.iter().find(|b| b.name == "minecraft:icicle").unwrap();
    for v in hybrid_multiversion::SUPPORTED
        .iter()
        .filter(|v| matches!(v.id, "26.3" | "26.2"))
    {
        let mut client = Client::new(v.id, v.protocol);
        let old = BlockStates::load(&format!("data/multiversion/{}/blocks.json", v.id));
        for state in icicle.first..icicle.first + icicle.count() {
            let mut fields = 7i64.to_be_bytes().to_vec();
            fields.extend(varint(state));
            let out = client.send("block_update", &fields);
            let mut r = Reader::new(&out);
            r.varint().unwrap();
            r.skip(8).unwrap();
            let (got, got_values) = BlockStates::of(&old, r.varint().unwrap()).unwrap();
            let (_, values) = BlockStates::of(&new, state).unwrap();
            assert_eq!(got.name, "minecraft:pointed_dripstone", "{}", v.id);
            for kept in ["thickness", "vertical_direction", "waterlogged"] {
                let got = got_values.iter().find(|(n, _)| *n == kept);
                assert_eq!(
                    got,
                    values.iter().find(|(n, _)| *n == kept),
                    "{} {kept}",
                    v.id
                );
            }
        }
    }
}

/// Beds have no block entity since 26.2, but the clients before draw a bed only with one,
/// which they create for the block entities a chunk lists: every bed in a chunk gets one.
#[test]
fn beds_in_chunks_get_block_entities_on_older_versions() {
    let new = BlockStates::load("data/vanilla/blocks.json");
    let bed = new
        .iter()
        .find(|b| b.name == "minecraft:red_bed")
        .unwrap()
        .first
        + 3;
    // The bed at x 3, y 1, z 5 of the lowest section.
    let index = (1 << 8) | (5 << 4) | 3;
    let mut chunk = Vec::new();
    chunk.extend(1i32.to_be_bytes());
    chunk.extend(2i32.to_be_bytes());
    chunk.extend([1, 4, 1]);
    chunk.extend(9i64.to_be_bytes());
    let mut sec = vec![0, 1, 0, 0, 4];
    sec.extend(varint(2));
    sec.extend(varint(0));
    sec.extend(varint(bed));
    for word in 0..256 {
        let v: u64 = if word == index / 16 {
            1 << ((index % 16) * 4)
        } else {
            0
        };
        sec.extend(v.to_be_bytes());
    }
    sec.extend([0, 0]);
    chunk.extend(varint(jcast::len(sec.len())));
    chunk.extend(sec);
    chunk.push(0);
    chunk.extend([0, 0, 0, 0, 0, 0]);
    for v in hybrid_multiversion::SUPPORTED {
        let mut client = Client::new(v.id, v.protocol);
        let out = client.send("level_chunk_with_light", &chunk);
        // Packed xz, y (-64 + 1), type, no data.
        let mut entry = vec![0x35];
        entry.extend((-63i16).to_be_bytes());
        let listed = out.windows(3).any(|w| w == entry.as_slice());
        if let Some(bed) = client
            .block_entities
            .iter()
            .position(|e| e == "minecraft:bed")
        {
            entry.extend(varint(i32::try_from(bed).unwrap()));
            entry.push(0);
            assert!(
                out.windows(entry.len()).any(|w| w == entry.as_slice()),
                "no bed block entity for {}",
                v.id
            );
        } else {
            assert!(!listed, "bed block entity for {}", v.id);
        }
    }
}

/// The server owner's stand-ins (`multiversion-blocks.toml`) replace the built-in ones block by
/// block: properties of the same name or a mapped name carry over, an entry for one version wins
/// there, and invalid entries are skipped with one warning each.
#[test]
fn server_owner_stand_ins_override_the_built_in_ones() {
    let stand_ins = StandIns::default();
    let warnings = stand_ins.load(
        r#"
[blocks]
"minecraft:icicle" = { block = "minecraft:amethyst_cluster", properties = { vertical_direction = "facing" } }
"minecraft:nonexistent" = "minecraft:stone"
"minecraft:sulfur_spike" = "minecraft:no_such_block"
"minecraft:ice_crystal" = { block = "minecraft:glass", properties = { size = "facing" } }
"minecraft:stone" = "minecraft:dirt"
"minecraft:snow_bricks" = "minecraft:crafter"

[versions."26.2".blocks]
"icicle" = "minecraft:glass"

[versions."0.1".blocks]
"minecraft:icicle" = "minecraft:glass"
"#,
    );
    let skipped = [
        "minecraft:nonexistent",
        "minecraft:sulfur_spike",
        "minecraft:ice_crystal",
        "minecraft:stone",
        "minecraft:snow_bricks is skipped for 1.20.2, 1.20.1",
        "versions.\"0.1\"",
    ];
    assert_eq!(warnings.len(), skipped.len(), "{warnings:#?}");
    for s in skipped {
        assert!(warnings.iter().any(|w| w.contains(s)), "{s}: {warnings:#?}");
    }
    let accepted = Accepted::all().with_stand_ins(stand_ins.clone());
    let new = BlockStates::load("data/vanilla/blocks.json");
    let icicle = new.iter().find(|b| b.name == "minecraft:icicle").unwrap();
    for (id, shown) in [
        ("26.3", "minecraft:amethyst_cluster"),
        ("26.2", "minecraft:glass"),
        ("1.21.4", "minecraft:amethyst_cluster"),
    ] {
        let v = hybrid_multiversion::SUPPORTED
            .iter()
            .find(|v| v.id == id)
            .unwrap();
        let mut client = Client::with(v.id, v.protocol, &accepted);
        let old = BlockStates::load(&format!("data/multiversion/{}/blocks.json", v.id));
        for state in icicle.first..icicle.first + icicle.count() {
            let mut fields = 7i64.to_be_bytes().to_vec();
            fields.extend(varint(state));
            let out = client.send("block_update", &fields);
            let mut r = Reader::new(&out);
            r.varint().unwrap();
            r.skip(8).unwrap();
            let (got, got_values) = BlockStates::of(&old, r.varint().unwrap()).unwrap();
            let (_, values) = BlockStates::of(&new, state).unwrap();
            assert_eq!(got.name, shown, "{id}");
            if shown == "minecraft:amethyst_cluster" {
                let value = |list: &[(&str, &str)], name: &str| {
                    list.iter().find(|(n, _)| *n == name).unwrap().1.to_owned()
                };
                assert_eq!(
                    value(&got_values, "waterlogged"),
                    value(&values, "waterlogged")
                );
                assert_eq!(
                    value(&got_values, "facing"),
                    value(&values, "vertical_direction")
                );
            }
        }
        assert!(
            stand_ins
                .shown(v)
                .iter()
                .any(|(s, t, own)| *s == "minecraft:icicle" && *t == Some(shown) && *own),
            "{id}"
        );
    }
    stand_ins.clear();
    assert_eq!(stand_ins.overridden(), Vec::new());
}
