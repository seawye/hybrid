//! Texts with hover events for older clients: the item and entity names their version has and
//! only the components it reads.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests may unwrap the values they build"
)]

use hybrid_multiversion::{Accepted, State};
use hybrid_nbt::{Budget, Compound, List, Tag, read::read_network};
use hybrid_protocol::codec::{Reader, write_varint};
use hybrid_protocol::ids::play::clientbound as cb;

/// The text of `packet` (a text and nothing else) as a client of `protocol` gets it.
fn translated(protocol: i32, id: i32, text: &Tag) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    write_varint(&mut body, id);
    hybrid_nbt::write::write_network(text, &mut body).unwrap();
    let adapter = Accepted::all().adapter(protocol, State::Play);
    let (_, mut half) = adapter.expect("supported").split();
    let out = half.translate(&body).expect("translates")?.to_vec();
    let mut r = Reader::new(&out);
    r.varint().unwrap();
    Some(r.rest().to_vec())
}

fn title(protocol: i32, text: &Tag) -> Compound {
    let bytes = translated(protocol, cb::SET_TITLE_TEXT, text).expect("kept");
    match read_network(&mut &bytes[..], &mut Budget::network()).unwrap() {
        Some(Tag::Compound(c)) => c,
        other => panic!("{other:?}"),
    }
}

fn hover(event: Compound) -> Tag {
    Tag::Compound(Compound::new().with("text", "x").with("hover_event", event))
}

fn item(id: &str) -> Compound {
    let components = Compound::new()
        .with("minecraft:custom_name", "Two words")
        .with("minecraft:lore", List(vec![Tag::from("line")]))
        .with(
            "minecraft:enchantments",
            Compound::new()
                .with("minecraft:sharpness", 5)
                .with("other:thing", 1),
        )
        .with("minecraft:attribute_modifiers", List(Vec::new()));
    Compound::new()
        .with("action", "show_item")
        .with("id", id)
        .with("count", 1)
        .with("components", components)
}

fn field<'a>(c: &'a Compound, key: &str) -> &'a Compound {
    c.get(key).and_then(Tag::as_compound).expect("a compound")
}

fn name<'a>(c: &'a Compound, key: &str) -> &'a str {
    c.get(key).and_then(Tag::as_str).unwrap_or_default()
}

#[test]
fn an_item_is_shown_as_the_client_knows_it() {
    let text = hover(item("minecraft:netherite_spear"));
    // 1.21.5: names of the version, the components with a stable form.
    let c = title(770, &text);
    let event = field(&c, "hover_event");
    assert_eq!(name(event, "id"), "minecraft:netherite_sword");
    let components = field(event, "components");
    assert_eq!(components.len(), 3);
    assert_eq!(name(components, "minecraft:custom_name"), "Two words");
    let levels = field(components, "minecraft:enchantments");
    assert_eq!(levels.len(), 1);
    assert!(levels.get("minecraft:sharpness").is_some());

    // 1.21.4: the older shape, texts inside components as JSON.
    let c = title(769, &text);
    let contents = field(field(&c, "hoverEvent"), "contents");
    assert_eq!(name(contents, "id"), "minecraft:netherite_sword");
    let components = field(contents, "components");
    assert_eq!(name(components, "minecraft:custom_name"), "\"Two words\"");
    let levels = field(field(components, "minecraft:enchantments"), "levels");
    assert_eq!(levels.len(), 1);

    // 1.20.4: items had a tag instead of components.
    let c = title(765, &text);
    let contents = field(field(&c, "hoverEvent"), "contents");
    assert!(contents.get("components").is_none());
}

#[test]
fn renamed_items_keep_their_older_name() {
    for (protocol, id, want) in [
        (772, "minecraft:iron_chain", "minecraft:chain"),
        (773, "minecraft:iron_chain", "minecraft:iron_chain"),
        (766, "minecraft:turtle_scute", "minecraft:turtle_scute"),
    ] {
        let c = title(protocol, &hover(item(id)));
        let shown = match c.get("hover_event") {
            Some(event) => event.as_compound().unwrap(),
            None => field(field(&c, "hoverEvent"), "contents"),
        };
        assert_eq!(name(shown, "id"), want, "{protocol}");
    }
}

/// Every item and entity type of the server, for every version: a name of that version.
#[test]
fn every_name_is_one_of_the_version() {
    for version in Accepted::all().versions() {
        let path = format!("data/multiversion/{}/registries.json", version.id);
        let path = hybrid_multiversion::data_paths::file(&path);
        let registries: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for (registry, action, old_key) in [
            (&hybrid_data::registry::ITEM, "show_item", "id"),
            (&hybrid_data::registry::ENTITY_TYPE, "show_entity", "type"),
        ] {
            let known: std::collections::HashSet<&str> = registries
                .get(registry.name)
                .and_then(|r| r.get("entries")?.as_array())
                .unwrap()
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect();
            let (mut shown, mut all) = (0, 0);
            for id in 0..u16::try_from(registry.len()).unwrap() {
                let id = registry.name(id).unwrap();
                let event = Compound::new().with("action", action).with("id", id);
                let event = event.with("uuid", Tag::uuid(1)).with("count", 1);
                let text = hover(event);
                all += 1;
                let c = if version.protocol < 765 {
                    let json = translated(version.protocol, cb::SET_TITLE_TEXT, &text).unwrap();
                    let json = Reader::new(&json).string(1 << 18).unwrap().to_owned();
                    hybrid_nbt::json::to_nbt(&serde_json::from_str(&json).unwrap())
                } else {
                    Tag::Compound(title(version.protocol, &text))
                };
                let c = c.as_compound().unwrap();
                let got = match (c.get("hover_event"), c.get("hoverEvent")) {
                    (Some(event), _) => name(event.as_compound().unwrap(), "id"),
                    (_, Some(event)) => {
                        name(field(event.as_compound().unwrap(), "contents"), old_key)
                    }
                    _ => continue,
                };
                shown += 1;
                assert!(known.contains(got), "{id} is {got:?} for {}", version.id);
            }
            assert!(shown * 10 > all * 9, "{shown} of {all} for {}", version.id);
        }
    }
}

#[test]
fn texts_in_a_hover_event_are_translated_too() {
    let inner = hover(item("minecraft:netherite_spear"));
    let outer = Compound::new()
        .with("action", "show_text")
        .with("value", inner);
    let c = title(770, &hover(outer));
    let value = field(field(&c, "hover_event"), "value");
    assert_eq!(
        name(field(value, "hover_event"), "id"),
        "minecraft:netherite_sword"
    );
}

/// A text too long for a client before 1.20.3 comes without what makes it long.
#[test]
fn json_texts_fit() {
    let long = Compound::new()
        .with("action", "show_text")
        .with("value", "y".repeat(60_000));
    let part = hover(long);
    let text = Tag::Compound(
        Compound::new()
            .with("text", "start")
            .with("extra", List(vec![part; 5])),
    );
    let bytes = translated(764, cb::SET_TITLE_TEXT, &text).unwrap();
    let json = Reader::new(&bytes).string(1 << 18).unwrap().to_owned();
    assert!(
        json.contains("start") && !json.contains("yyy"),
        "{}",
        json.len()
    );
}
