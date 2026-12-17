use crate::item::ItemStack;
use crate::state::context::{Env, MobContext};
use crate::state::level::block_entity::BlockEntity;
use crate::state::{Entities, Level};
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::text::Component;

pub(crate) trait BlockNbt {
    fn apply_block_entity_data(
        level: &mut Level,
        pos: BlockPos,
        stack: &ItemStack,
        game_master: bool,
    ) -> bool;
    fn apply_components(level: &mut Level, pos: BlockPos, stack: &ItemStack);
    fn collect_component(entity: &BlockEntity, id: u16) -> Option<Box<[u8]>>;
    fn collect_component_with(
        entity: &BlockEntity,
        kept: Option<&Compound>,
        id: u16,
    ) -> Option<Box<[u8]>>;
    fn decode_name(stack: &ItemStack) -> Option<Component>;
    fn encode_name(name: Option<&Component>) -> Option<Box<[u8]>>;
    fn load_component(nbt: &Compound, key: &str, type_id: u16) -> Option<Box<[u8]>>;
    fn save_component(out: &mut Compound, key: &str, type_id: u16, wire: &[u8]);
    fn read_state_codec(tag: &Tag) -> Option<BlockState>;
    fn save_full(
        entity: &BlockEntity,
        kept: Option<&Compound>,
        state: BlockState,
        pos: BlockPos,
    ) -> Compound;
    fn write_state_codec(state: BlockState) -> Tag;
}

pub(crate) trait LevelActions {
    fn with_mob_env<R>(
        level: &mut Level,
        f: impl FnOnce(&Level, &mut Entities, &mut Env<'_>, &mut MobContext) -> R,
    ) -> R;
}
