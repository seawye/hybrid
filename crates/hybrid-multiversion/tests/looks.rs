//! The components that decide how an item looks, for clients on both sides of every version
//! boundary: what the server sends, what the client gets (written by hand from its wire
//! format), and that the stack its creative inventory sends back is the server's again.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "tests may unwrap, index and do unchecked arithmetic on the values they build"
)]

use hybrid_multiversion::{Accepted, ClientboundHalf, ServerboundHalf, State};
use hybrid_protocol::codec::{write_str, write_varint};
use serde_json::Value;

const SERVER: i32 = hybrid_protocol::PROTOCOL_VERSION;

/// Versions with data components.
const VERSIONS: &[&str] = &[
    "1.20.6", "1.21.1", "1.21.3", "1.21.4", "1.21.5", "1.21.6", "1.21.8", "1.21.10", "1.21.11",
    "26.1.2", "26.2", "26.3", "26.4",
];

fn json(path: &str) -> Value {
    let p = hybrid_multiversion::data_paths::file(path);
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// One version's ids by name.
struct Ids {
    protocol: i32,
    registries: Value,
    packets: Value,
}

impl Ids {
    fn server() -> Self {
        Self {
            protocol: SERVER,
            registries: json("data/vanilla/registries.json"),
            packets: json("data/vanilla/packets.json"),
        }
    }

    fn of(dir: &str) -> Self {
        let path = format!("data/multiversion/{dir}");
        let version = hybrid_multiversion::data_paths::file(&format!("{path}/version.toml"));
        let version = std::fs::read_to_string(version).unwrap();
        let protocol = version.lines().find_map(|l| l.strip_prefix("protocol = "));
        Self {
            protocol: protocol.unwrap().parse().unwrap(),
            registries: json(&format!("{path}/registries.json")),
            packets: json(&format!("{path}/packets.json")),
        }
    }

    fn position(list: &Value, name: &str) -> Option<i32> {
        let name = format!("minecraft:{name}");
        let i = list.as_array()?.iter().position(|e| *e == *name)?;
        i32::try_from(i).ok()
    }

    fn id(&self, registry: &str, name: &str) -> Option<i32> {
        Self::position(&self.registries[registry]["entries"], name)
    }

    fn item(&self, name: &str) -> Vec<u8> {
        varint(self.id("minecraft:item", name).unwrap())
    }

    fn component(&self, name: &str) -> Option<i32> {
        self.id("minecraft:data_component_type", name)
    }

    fn packet(&self, direction: &str, name: &str, fields: &[u8]) -> Vec<u8> {
        let id = Self::position(&self.packets["play"][direction], name).unwrap();
        [&varint(id), fields].concat()
    }

    fn slot(&self, stack: &[u8]) -> Vec<u8> {
        let fields = [&[0, 0, 0, 36], stack].concat();
        self.packet("clientbound", "container_set_slot", &fields)
    }

    fn creative(&self, stack: &[u8]) -> Vec<u8> {
        let fields = [&[0, 36], stack].concat();
        self.packet("serverbound", "set_creative_mode_slot", &fields)
    }

    /// One `item` with the added components this version has; `delimited`: as clients send it.
    fn stack(&self, item: &str, added: &[(&str, Vec<u8>)], delimited: bool) -> Vec<u8> {
        let mut values = Vec::new();
        let mut n = 0;
        for (name, value) in added {
            let Some(t) = self.component(name) else {
                continue;
            };
            values.extend(varint(t));
            if delimited && self.protocol >= 770 {
                values.extend(varint(i32::try_from(value.len()).unwrap()));
            }
            values.extend(value);
            n += 1;
        }
        [vec![1], self.item(item), varint(n), vec![0], values].concat()
    }

    /// A stack inside another one: a template since 26.1.
    fn nested(&self, item: &str, added: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let stack = self.stack(item, added, false);
        if self.protocol < 775 {
            return stack;
        }
        let item = self.item(item);
        [&item, &[1][..], &stack[1 + item.len()..]].concat()
    }

    /// A sound holder; `None` in the form this version has for no sound.
    fn sound(&self, name: Option<&str>) -> Vec<u8> {
        let id = |n| varint(self.id("minecraft:sound_event", n).unwrap() + 1);
        match (name, self.protocol >= 778) {
            (Some(n), true) => [vec![1], id(n)].concat(),
            (None, true) => vec![0],
            (n, false) => id(n.unwrap_or("intentionally_empty")),
        }
    }

    /// `equippable` on the head, for zombies, with an own asset.
    fn equippable(&self) -> Vec<u8> {
        let p = self.protocol;
        let mut out = vec![4];
        out.extend(self.sound(Some("item.armor.equip_iron")));
        out.push(1);
        write_str(&mut out, "my:hat");
        out.extend([0, 1, 2]);
        out.extend(varint(self.id("minecraft:entity_type", "zombie").unwrap()));
        out.extend([1, 0, 1]);
        if p >= 770 {
            out.push(0);
        }
        if p >= 771 {
            out.push(0);
            out.extend(self.sound(None));
        }
        out
    }

    /// A complete profile with a texture.
    fn profile(&self) -> Vec<u8> {
        let new = self.protocol >= 773;
        let mut out = vec![1];
        if new {
            out.extend([7; 16]);
            write_str(&mut out, "Alex");
        } else {
            write_str(&mut out, "Alex");
            out.push(1);
            out.extend([7; 16]);
        }
        out.push(1);
        write_str(&mut out, "textures");
        write_str(&mut out, "e30=");
        out.push(0);
        if new {
            out.extend([0; 4]);
        }
        out
    }

    /// `pot_decorations` with an angler sherd on the left.
    fn pot(&self) -> Vec<u8> {
        let sherd = "angler_pottery_sherd";
        if self.protocol >= 777 {
            [vec![0, 1], self.item(sherd), vec![1, 0, 0, 0, 0]].concat()
        } else {
            [vec![2], self.item("brick"), self.item(sherd)].concat()
        }
    }

    /// `tooltip_display` that hides `hidden`.
    fn tooltip(&self, hidden: &[&str]) -> Vec<u8> {
        let mut out = if self.protocol >= 778 {
            vec![1, 0]
        } else {
            vec![0]
        };
        out.extend(varint(i32::try_from(hidden.len()).unwrap()));
        for name in hidden {
            out.extend(varint(self.component(name).unwrap()));
        }
        out
    }

    /// The looks whose place in the patch no version changes.
    fn looks(&self) -> Vec<(&'static str, Vec<u8>)> {
        let explosion = [&[2, 1][..], &[0, 1, 2, 3], &[0, 1, 0]].concat();
        let charged = [
            vec![1],
            self.nested("arrow", &[("item_model", text("my:arrow"))]),
        ];
        let tracker = [vec![1], text("minecraft:overworld"), vec![9; 8], vec![1]];
        vec![
            ("item_model", text("my:model")),
            ("tooltip_style", text("my:frame")),
            ("equippable", self.equippable()),
            ("profile", self.profile()),
            (
                "banner_patterns",
                [vec![1, 0], text("my:stripe"), text("key"), vec![3]].concat(),
            ),
            ("firework_explosion", explosion.clone()),
            ("fireworks", [vec![2, 1], explosion].concat()),
            ("charged_projectiles", charged.concat()),
            ("pot_decorations", self.pot()),
            ("block_state", [vec![1], text("level"), text("3")].concat()),
            ("lodestone_tracker", tracker.concat()),
        ]
    }
}

fn varint(v: i32) -> Vec<u8> {
    let mut out = Vec::new();
    write_varint(&mut out, v);
    out
}

fn text(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_str(&mut out, s);
    out
}

fn halves(protocol: i32) -> (ServerboundHalf, ClientboundHalf) {
    let adapter = Accepted::all().adapter(protocol, State::Play);
    adapter.unwrap().split()
}

/// The server's `stack` reaches the client as `old`, and `sent` comes back as `returned`.
fn both_ways(ids: &Ids, stack: &[u8], old: &[u8], sent: &[u8], returned: &[u8]) {
    let server = Ids::server();
    let p = ids.protocol;
    let (mut s, mut c) = halves(p);
    let down = c.translate(&server.slot(stack)).unwrap();
    assert_eq!(down, Some(&ids.slot(old)[..]), "to {p}");
    let up = s.translate(&ids.creative(sent)).unwrap();
    assert_eq!(up, Some(&server.creative(returned)[..]), "from {p}");
}

#[test]
fn looks_reach_every_version_that_has_them_and_come_back() {
    let server = Ids::server();
    for dir in VERSIONS {
        let ids = Ids::of(dir);
        let has = |name: &str| ids.component(name).is_some();
        for name in ["item_model", "tooltip_style", "equippable"] {
            assert_eq!(has(name), ids.protocol >= 768, "{name} in {dir}");
        }
        let (looks, old) = (server.looks(), ids.looks());
        for ((name, value), (_, old)) in looks.into_iter().zip(old) {
            // A stack inside another one loses what the client does not know, too.
            let returned = if has(name) && name != "charged_projectiles" || has("item_model") {
                vec![(name, value.clone())]
            } else {
                vec![(name, [vec![1], server.nested("arrow", &[])].concat())]
            };
            let returned: Vec<_> = returned.into_iter().filter(|_| has(name)).collect();
            let old = [(name, old)];
            both_ways(
                &ids,
                &server.stack("stick", &[(name, value)], false),
                &ids.stack("stick", &old, false),
                &ids.stack("stick", &old, true),
                &server.stack("stick", &returned, true),
            );
        }
    }
}

/// Shulker box contents and their looks: the item ids inside follow the version both ways.
#[test]
fn nested_stacks_come_back_unchanged() {
    let contents = |ids: &Ids| {
        let mut inner = vec![("custom_name", vec![8, 0, 1, b'n'])];
        if ids.component("item_model").is_some() {
            inner.push(("item_model", text("my:model")));
            inner.push(("equippable", ids.equippable()));
        }
        let present: &[u8] = if ids.protocol >= 775 { &[1, 1] } else { &[1] };
        [present, &ids.nested("wind_charge", &inner)].concat()
    };
    let server = Ids::server();
    for dir in VERSIONS {
        let ids = Ids::of(dir);
        if ids.component("item_model").is_none() {
            continue;
        }
        let (new, old) = (contents(&server), contents(&ids));
        both_ways(
            &ids,
            &server.stack("shulker_box", &[("container", new.clone())], false),
            &ids.stack("shulker_box", &[("container", old.clone())], false),
            &ids.stack("shulker_box", &[("container", old)], true),
            &server.stack("shulker_box", &[("container", new)], true),
        );
    }
}

/// 26.2 and 26.3 clients have (nearly) every component; the changed ones come back, too.
#[test]
fn consumable_of_newer_clients_comes_back() {
    let server = Ids::server();
    let value = |ids: &Ids, sound| [vec![0, 0, 0, 0, 1], ids.sound(sound), vec![1, 0]].concat();
    for dir in ["26.2", "26.3", "26.4"] {
        let ids = Ids::of(dir);
        for sound in [None, Some("entity.generic.eat")] {
            let (new, old) = (value(&server, sound), value(&ids, sound));
            both_ways(
                &ids,
                &server.stack("stick", &[("consumable", new.clone())], false),
                &ids.stack("stick", &[("consumable", old.clone())], false),
                &ids.stack("stick", &[("consumable", old)], true),
                &server.stack("stick", &[("consumable", new)], true),
            );
        }
    }
}

/// Hidden tooltip lines: a list since 1.21.5, a flag in each component before.
#[test]
fn hidden_tooltip_lines_every_version() {
    const HIDDEN: &[&str] = &["enchantments", "attribute_modifiers", "potion_contents"];
    let server = Ids::server();
    for dir in VERSIONS {
        let ids = Ids::of(dir);
        let new = ids.protocol >= 770;
        let patch = |ids: &Ids, hidden: &[&str]| {
            let flag: &[u8] = if ids.protocol >= 770 { &[] } else { &[0] };
            let potion: &[u8] = if ids.protocol >= 768 {
                &[0, 0, 0, 0]
            } else {
                &[0, 0, 0]
            };
            let mut list = vec![
                ("enchantments", [&[0], flag].concat()),
                ("potion_contents", potion.to_vec()),
            ];
            if ids.protocol >= 770 {
                list.push(("tooltip_display", ids.tooltip(hidden)));
            } else {
                list.push(("attribute_modifiers", vec![0, 0]));
                list.push(("hide_additional_tooltip", vec![]));
            }
            list
        };
        // The flags have no order: the components come first.
        let back = ["enchantments", "attribute_modifiers", "potion_contents"];
        let returned = patch(&server, if new { HIDDEN } else { &back });
        both_ways(
            &ids,
            &server.stack("stick", &patch(&server, HIDDEN), false),
            &ids.stack("stick", &patch(&ids, HIDDEN), false),
            &ids.stack("stick", &patch(&ids, HIDDEN), true),
            &server.stack("stick", &returned, true),
        );
    }
}

/// Vanilla's model of an item the client lacks is its stand-in's, a renamed item's its old one.
#[test]
fn unknown_vanilla_models_become_the_stand_ins() {
    let server = Ids::server();
    for (dir, model, old) in [
        ("26.2", "minecraft:poplar_planks", "minecraft:oak_planks"),
        ("1.21.4", "minecraft:poplar_planks", "minecraft:oak_planks"),
        ("1.21.4", "minecraft:copper_nugget", "minecraft:iron_nugget"),
        ("1.21.8", "minecraft:iron_chain", "minecraft:chain"),
        ("1.21.10", "minecraft:iron_chain", "minecraft:iron_chain"),
        ("1.21.3", "minecraft:diamond", "minecraft:diamond"),
        ("1.21.3", "my:poplar_planks", "my:poplar_planks"),
    ] {
        let ids = Ids::of(dir);
        let (_, mut c) = halves(ids.protocol);
        let sent = server.slot(&server.stack("stick", &[("item_model", text(model))], false));
        let expected = ids.slot(&ids.stack("stick", &[("item_model", text(old))], false));
        assert_eq!(c.translate(&sent).unwrap(), Some(&expected[..]), "{dir}");
    }
}

/// A removed item model is removed for the versions that know it.
#[test]
fn removed_components_every_version() {
    let server = Ids::server();
    for dir in VERSIONS {
        let ids = Ids::of(dir);
        let stack = |ids: &Ids| {
            let removed = ids.component("item_model").map(varint).unwrap_or_default();
            let n = u8::from(!removed.is_empty());
            [vec![1], ids.item("stick"), vec![0, n], removed].concat()
        };
        let (new, old) = (stack(&server), stack(&ids));
        let back = if ids.component("item_model").is_some() {
            new.clone()
        } else {
            [vec![1], server.item("stick"), vec![0, 0]].concat()
        };
        both_ways(&ids, &new, &old, &old, &back);
    }
}

/// Clients before 1.20.5 have no components: stacks with all of these still arrive.
#[test]
fn stacks_with_looks_reach_clients_without_components() {
    let server = Ids::server();
    let mut patch = server.looks();
    patch.push(("tooltip_display", server.tooltip(&["attribute_modifiers"])));
    let stack = server.slot(&server.stack("stick", &patch, false));
    for dir in ["1.20.1", "1.20.2", "1.20.4"] {
        let ids = Ids::of(dir);
        let (_, mut c) = halves(ids.protocol);
        let down = c.translate(&stack).unwrap().unwrap().to_vec();
        let mut tag = Vec::new();
        tag.extend([3, 0, 9]);
        tag.extend(b"HideFlags");
        tag.extend([0, 0, 0, 2, 0]);
        assert!(down.ends_with(&tag), "{dir}: {down:?}");
    }
}

/// A merchant's cost names exact components: a client only compares the ones it gets.
#[test]
fn exact_predicates_every_version() {
    let server = Ids::server();
    for dir in VERSIONS {
        let ids = Ids::of(dir);
        let offers = |ids: &Ids| {
            let mut cost = [ids.item("stick"), vec![1]].concat();
            let model = ids.component("item_model");
            cost.push(u8::from(model.is_some()));
            if let Some(t) = model {
                cost.extend([varint(t), text("my:coin")].concat());
            }
            let result = ids.stack("apple", &[], false);
            let fields = [vec![1, 1], cost, result, vec![0; 26], vec![1, 0, 1, 1]].concat();
            ids.packet("clientbound", "merchant_offers", &fields)
        };
        let (_, mut c) = halves(ids.protocol);
        let down = c.translate(&offers(&server)).unwrap();
        assert_eq!(down, Some(&offers(&ids)[..]), "{dir}");
    }
}

/// Stacks inside stacks end at a bounded depth: the packet is dropped, not the server.
#[test]
fn deeply_nested_stacks_are_dropped() {
    let ids = Ids::of("26.3");
    for name in ["use_remainder", "container"] {
        let list: &[u8] = if name == "container" { &[1, 1] } else { &[] };
        let level = [
            list,
            &ids.item("stick"),
            &[1, 1, 0],
            &varint(ids.component(name).unwrap()),
        ]
        .concat();
        let mut value = level.repeat(20_000);
        value.extend([list, &ids.item("stick"), &[1, 0, 0]].concat());
        let stack = ids.stack("stick", &[(name, value)], true);
        let (mut s, _) = halves(ids.protocol);
        assert_eq!(s.translate(&ids.creative(&stack)).unwrap(), None, "{name}");
    }
}
