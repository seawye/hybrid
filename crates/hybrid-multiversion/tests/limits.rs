//! Item stacks as large as the server accepts them reach clients of every version, and a
//! component an older version cannot hold costs the client that component, not the packet.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests may unwrap the values they build"
)]

use hybrid_multiversion::{Accepted, State};
use hybrid_protocol::codec::{Encode, write_varint};
use hybrid_protocol::components_nbt::from_nbt;
use hybrid_protocol::ids::play::clientbound as cb;
use hybrid_protocol::item::{ComponentPatch, InstalledRegistries, ItemStack};
use serde_json::{Value, json};

fn stack(item: &str, component: &str, value: &Value) -> ItemStack {
    let id = hybrid_data::registry::DATA_COMPONENT_TYPE
        .id(component)
        .unwrap();
    let tag = hybrid_nbt::json::to_nbt(value);
    let mut patch = ComponentPatch::default();
    patch.set(id, from_nbt(id, &tag, &InstalledRegistries).expect("valid"));
    ItemStack {
        item: hybrid_data::registry::ITEM.id(item).unwrap(),
        count: 1,
        patch: Some(Box::new(patch)),
    }
}

/// An inventory of `first` and a named stack reaches every version with the named one.
fn arrives(first: &ItemStack, what: &str) {
    let name = "the stack after it";
    let named = stack("minecraft:stick", "minecraft:custom_name", &json!(name));
    let mut body = Vec::new();
    write_varint(&mut body, cb::CONTAINER_SET_CONTENT);
    for n in [1, 1, 2] {
        write_varint(&mut body, n);
    }
    first.encode(&mut body);
    named.encode(&mut body);
    ItemStack::EMPTY.encode(&mut body);
    for version in Accepted::all().versions() {
        let adapter = Accepted::all().adapter(version.protocol, State::Play);
        let (_, mut half) = adapter.expect("supported").split();
        let out = half.translate(&body);
        let out = out.unwrap_or_else(|e| panic!("{what} for {}: {e}", version.id));
        let out = out.expect("a packet");
        assert!(
            out.windows(name.len()).any(|w| w == name.as_bytes()),
            "{what} for {}",
            version.id
        );
    }
}

#[test]
fn long_lists_arrive() {
    let effect = json!({"id": "minecraft:speed", "duration": 20});
    arrives(
        &stack(
            "minecraft:potion",
            "minecraft:potion_contents",
            &json!({"custom_effects": vec![effect; 1000]}),
        ),
        "a potion",
    );
    arrives(
        &stack(
            "minecraft:stick",
            "minecraft:custom_model_data",
            &json!({"floats": vec![1.5; 1000], "colors": vec![1; 1000]}),
        ),
        "model data",
    );
}

#[test]
fn deep_values_cost_only_themselves() {
    let mut effect = json!({"id": "minecraft:speed", "duration": 20});
    for _ in 0..30 {
        effect = json!({"id": "minecraft:speed", "duration": 20, "hidden_effect": effect});
    }
    arrives(
        &stack(
            "minecraft:potion",
            "minecraft:potion_contents",
            &json!({"custom_effects": [effect]}),
        ),
        "hidden effects",
    );
    let mut item = json!({"id": "minecraft:stone"});
    for _ in 0..8 {
        item = json!({"id": "minecraft:bundle",
            "components": {"minecraft:bundle_contents": [item]}});
    }
    arrives(
        &stack(
            "minecraft:bundle",
            "minecraft:bundle_contents",
            &json!([item]),
        ),
        "nested bundles",
    );
}
