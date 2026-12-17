//! Block states in NBT (`NbtUtils`).

use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, Tag};

/// `NbtUtils.readBlockState`.
pub fn read_block_state(c: &Compound) -> BlockState {
    let Some(Tag::String(name)) = c.get("Name") else {
        return BlockState::AIR;
    };
    let Some(block) = hybrid_data::block::BlockId::by_name(name) else {
        return BlockState::AIR;
    };
    let mut state = block.default_state();
    if let Some(Tag::Compound(props)) = c.get("Properties") {
        for (key, value) in props.iter() {
            if let Tag::String(value) = value {
                state = state.with_by_name(key, value).unwrap_or(state);
            }
        }
    }
    state
}
