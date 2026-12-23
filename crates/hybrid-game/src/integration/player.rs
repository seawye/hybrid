use crate::actions::{Game, PlayerActions, PlayerUse};
use crate::event::Place;
use crate::item::ItemStack;
use crate::mob_kind::Kind;
use crate::physics::Blocks;
use crate::state::context::{Env, MobContext};
use crate::state::hooks::{GameHooks, HookWorld};
use crate::state::inventory::{Drop, PlayerInventory};
use crate::state::{Entities, Level};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_config::GameMode;
use hybrid_data::block::BlockState;
use hybrid_data::item::ItemId;
use hybrid_gamedata::GameData;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::EntityId;

impl PlayerActions for Game {
    #[inline(always)]
    fn check_inventory_in(level: &mut Level, player: EntityId) {
        crate::player::check_inventory_in(level, player);
    }
    #[inline(always)]
    fn apply_pending_teleports(ents: &mut Entities, env: &mut Env<'_>, player: EntityId) {
        crate::player::apply_pending_teleports(ents, env, player);
    }
    #[inline(always)]
    fn is_flying_vehicle(ents: &Entities, vehicle: EntityId) -> bool {
        crate::player::floating::is_flying_vehicle(ents, vehicle)
    }
    #[inline(always)]
    fn no_blocks_around(blocks: &dyn Blocks, aabb: Aabb) -> bool {
        crate::player::floating::no_blocks_around(blocks, aabb)
    }
    #[inline(always)]
    fn attack_entity(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
        target: EntityId,
    ) {
        crate::player::attack_entity(level, ents, env, cx, player, target);
    }
    #[inline(always)]
    fn drop_from_player(
        ents: &mut Entities,
        env: &mut Env<'_>,
        player: EntityId,
        stack: ItemStack,
        thrown: bool,
    ) {
        crate::player::items::drop_from_player(ents, env, player, stack, thrown);
    }
    #[inline(always)]
    fn drop_in_level(level: &mut Level, player: EntityId, drop: Drop) -> Option<EntityId> {
        crate::player::drop_in_level(level, player, drop)
    }
    #[inline(always)]
    fn translate(key: &str) -> Option<String> {
        crate::player::language::translate(key)
    }
    #[inline(always)]
    fn teleport_event(
        hooks: Option<&dyn GameHooks>,
        world: HookWorld<'_>,
        id: EntityId,
        cause: u32,
        to: Place,
    ) -> Option<Place> {
        crate::player::teleport_event(hooks, world, id, cause, to)
    }
    #[inline(always)]
    fn teleport_within_world(
        ents: &mut Entities,
        id: EntityId,
        pos: Vec3,
        y_rot: f32,
        x_rot: f32,
        relatives: i32,
    ) -> Option<Vec3> {
        crate::player::teleport_within_world(ents, id, pos, y_rot, x_rot, relatives)
    }
    #[inline(always)]
    fn mark_emptied(ents: &mut Entities, player: EntityId) {
        crate::player::using::mark_emptied(ents, player);
    }
    #[inline(always)]
    fn start_using(
        ents: &mut Entities,
        env: &mut Env<'_>,
        player: EntityId,
        hand: Hand,
        stack: &ItemStack,
        duration: i32,
    ) {
        crate::player::using::start_using(ents, env, player, hand, stack, duration);
    }
    #[inline(always)]
    fn use_duration(data: Option<&GameData>, stack: &ItemStack) -> i32 {
        crate::player::using::use_duration(data, stack)
    }
    #[inline(always)]
    fn use_vibrations(stack: &ItemStack) -> bool {
        crate::player::using::use_vibrations(stack)
    }
}

impl PlayerUse for Game {
    #[inline(always)]
    fn apply_block_state_component(stack: &ItemStack, state: BlockState) -> Option<BlockState> {
        crate::player::play::apply_block_state_component(stack, state)
    }
    #[inline(always)]
    fn equipment_attribute(
        data: Option<&GameData>,
        inventory: &PlayerInventory,
        name: &str,
        base: f64,
    ) -> f64 {
        crate::player::play::equipment_attribute(data, inventory, name, base)
    }
    #[inline(always)]
    fn interaction_ranges(
        data: Option<&GameData>,
        inventory: &PlayerInventory,
        game_mode: GameMode,
    ) -> (f64, f64) {
        crate::player::interaction_ranges(data, inventory, game_mode)
    }
    #[inline(always)]
    fn adventure_allows(
        data: &GameData,
        level: Option<&Level>,
        component: Option<&[u8]>,
        pos: BlockPos,
    ) -> bool {
        crate::player::play::item_use::adventure_allows(data, level, component, pos)
    }
    #[inline(always)]
    fn mob_bucket_kind(id: ItemId) -> Option<Kind> {
        crate::player::play::item_use::mob_bucket_kind(id)
    }
    #[inline(always)]
    fn mob_bucket_sound(kind: Kind) -> &'static str {
        crate::player::play::item_use::mob_bucket_sound(kind)
    }
    #[inline(always)]
    fn release_mob(level: &mut Level, kind: Kind, stack: &ItemStack, pos: BlockPos) {
        crate::player::play::item_use::release_mob(level, kind, stack, pos);
    }
    #[inline(always)]
    fn play_fire_charge_sound(level: &mut Level, pos: BlockPos) {
        crate::player::play::item_use::play_fire_charge_sound(level, pos);
    }
}
