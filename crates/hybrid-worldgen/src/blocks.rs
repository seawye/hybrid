//! Block states and block tags as world generation reads them from data packs.

use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::registry::{HolderSetRef, qualify};
use hybrid_datapack::LoadedPacks;
use serde_json::Value;

pub use hybrid_block::BlockSet;

use crate::Error;

/// Parses a block state as `BlockState.CODEC` writes it: `"minecraft:stone"`,
/// `{"id": "minecraft:water", "properties": {"level": "0"}}` (26.3's `FULL_CODEC`) or the older
/// `{"Name": …, "Properties": {…}}`.
pub fn parse_block_state(json: &Value) -> Result<BlockState, Error> {
    let (name, properties) = match json {
        Value::String(name) => (name.as_str(), None),
        Value::Object(map) => {
            let (name_key, properties_key) = if map.contains_key("id") {
                ("id", "properties")
            } else {
                ("Name", "Properties")
            };
            (
                map.get(name_key)
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::new(format!("block state without id: {json}")))?,
                map.get(properties_key).and_then(Value::as_object),
            )
        }
        _ => return Err(Error::new(format!("invalid block state {json}"))),
    };
    let name = qualify(name);
    let block =
        BlockId::by_name(&name).ok_or_else(|| Error::new(format!("unknown block {name}")))?;
    let mut state = block.default_state();
    if let Some(properties) = properties {
        for (key, value) in properties {
            let value = value
                .as_str()
                .ok_or_else(|| Error::new(format!("{name}: property {key} is not a string")))?;
            // Vanilla's `BlockState.CODEC` (`StateHolder`) ignores unknown or invalid property
            // entries instead of aborting datapack worldgen load (e.g. Terralith's `blackstone`
            // with `axis=y`).
            if let Some(next) = state.with_by_name(key, value) {
                state = next;
            }
        }
    }
    Ok(state)
}

/// The default state of a block by name; panics for unknown names (programming error).
#[allow(
    clippy::panic,
    reason = "called with Vanilla block names written in the code, never with names from data"
)]
pub fn default_state(name: &str) -> BlockState {
    BlockId::by_name(name)
        .unwrap_or_else(|| panic!("unknown block {name}"))
        .default_state()
}

/// Parses a `HolderSet<Block>`: `"minecraft:stone"`, `["minecraft:stone", ...]` or `"#tag"`.
pub fn parse_block_set(packs: &LoadedPacks, json: &Value) -> Result<BlockSet, Error> {
    let mut set = BlockSet::default();
    let mut add = |name: &str| -> Result<(), Error> {
        if let HolderSetRef::Tag(tag) = HolderSetRef::parse(name) {
            set.extend(&BlockSet::from_tag(packs, &tag));
            return Ok(());
        }
        let name = qualify(name);
        let block =
            BlockId::by_name(&name).ok_or_else(|| Error::new(format!("unknown block {name}")))?;
        set.insert(block);
        Ok(())
    };
    match json {
        Value::String(name) => add(name)?,
        Value::Array(items) => {
            for item in items {
                add(item
                    .as_str()
                    .ok_or_else(|| Error::new(format!("invalid block {item}")))?)?;
            }
        }
        other => return Err(Error::new(format!("invalid block set {other}"))),
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_block_state_ignores_unknown_properties() {
        let parsed = parse_block_state(&json!({
            "Name": "minecraft:blackstone",
            "Properties": { "axis": "y" }
        }))
        .expect("unknown properties should be ignored like Vanilla BlockState.CODEC");
        assert_eq!(parsed, default_state("minecraft:blackstone"));
    }
}
