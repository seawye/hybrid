use crate::actions::{BlockNbt, Game, LevelActions};
use crate::item::ItemStack;
use crate::state::context::{Env, MobContext};
use crate::state::level::block_entity::BlockEntity;
use crate::state::{Entities, Level};
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::text::Component;

impl BlockNbt for Game {
    #[inline(always)]
    fn apply_block_entity_data(
        level: &mut Level,
        pos: BlockPos,
        stack: &ItemStack,
        game_master: bool,
    ) -> bool {
        crate::level::block_entity::apply_block_entity_data(level, pos, stack, game_master)
    }
    #[inline(always)]
    fn apply_components(level: &mut Level, pos: BlockPos, stack: &ItemStack) {
        crate::level::block_entity::apply_components(level, pos, stack);
    }
    #[inline(always)]
    fn collect_component(entity: &BlockEntity, id: u16) -> Option<Box<[u8]>> {
        crate::level::block_entity::collect_component(entity, id)
    }
    #[inline(always)]
    fn collect_component_with(
        entity: &BlockEntity,
        kept: Option<&Compound>,
        id: u16,
    ) -> Option<Box<[u8]>> {
        crate::level::block_entity::collect_component_with(entity, kept, id)
    }
    #[inline(always)]
    fn decode_name(stack: &ItemStack) -> Option<Component> {
        crate::level::block_entity::decode_name(stack)
    }
    #[inline(always)]
    fn encode_name(name: Option<&Component>) -> Option<Box<[u8]>> {
        crate::level::block_entity::encode_name(name)
    }
    #[inline(always)]
    fn load_component(nbt: &Compound, key: &str, type_id: u16) -> Option<Box<[u8]>> {
        crate::level::block_entity::load_component(nbt, key, type_id)
    }
    #[inline(always)]
    fn save_component(out: &mut Compound, key: &str, type_id: u16, wire: &[u8]) {
        crate::level::block_entity::save_component(out, key, type_id, wire);
    }
    #[inline(always)]
    fn read_state_codec(tag: &Tag) -> Option<BlockState> {
        crate::level::block_entity::read_state_codec(tag)
    }
    #[inline(always)]
    fn save_full(
        entity: &BlockEntity,
        kept: Option<&Compound>,
        state: BlockState,
        pos: BlockPos,
    ) -> Compound {
        crate::level::block_entity::save_full(entity, kept, state, pos)
    }
    #[inline(always)]
    fn write_state_codec(state: BlockState) -> Tag {
        crate::level::block_entity::write_state_codec(state)
    }
}

impl LevelActions for Game {
    #[inline(always)]
    fn with_mob_env<R>(
        level: &mut Level,
        f: impl FnOnce(&Level, &mut Entities, &mut Env<'_>, &mut MobContext) -> R,
    ) -> R {
        crate::level::mob_env::with_mob_env(level, f)
    }
}
