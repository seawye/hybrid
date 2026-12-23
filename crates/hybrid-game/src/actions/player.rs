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

pub(crate) trait PlayerActions {
    fn check_inventory_in(level: &mut Level, player: EntityId);
    fn apply_pending_teleports(ents: &mut Entities, env: &mut Env<'_>, player: EntityId);
    fn is_flying_vehicle(ents: &Entities, vehicle: EntityId) -> bool;
    fn no_blocks_around(blocks: &dyn Blocks, aabb: Aabb) -> bool;
    fn attack_entity(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
        target: EntityId,
    );
    fn drop_from_player(
        ents: &mut Entities,
        env: &mut Env<'_>,
        player: EntityId,
        stack: ItemStack,
        thrown: bool,
    );
    fn drop_in_level(level: &mut Level, player: EntityId, drop: Drop) -> Option<EntityId>;
    fn translate(key: &str) -> Option<String>;
    fn teleport_event(
        hooks: Option<&dyn GameHooks>,
        world: HookWorld<'_>,
        id: EntityId,
        cause: u32,
        to: Place,
    ) -> Option<Place>;
    fn teleport_within_world(
        ents: &mut Entities,
        id: EntityId,
        pos: Vec3,
        y_rot: f32,
        x_rot: f32,
        relatives: i32,
    ) -> Option<Vec3>;
    fn mark_emptied(ents: &mut Entities, player: EntityId);
    fn start_using(
        ents: &mut Entities,
        env: &mut Env<'_>,
        player: EntityId,
        hand: Hand,
        stack: &ItemStack,
        duration: i32,
    );
    fn use_duration(data: Option<&GameData>, stack: &ItemStack) -> i32;
    fn use_vibrations(stack: &ItemStack) -> bool;
}

pub(crate) trait PlayerUse {
    fn apply_block_state_component(stack: &ItemStack, state: BlockState) -> Option<BlockState>;
    fn equipment_attribute(
        data: Option<&GameData>,
        inventory: &PlayerInventory,
        name: &str,
        base: f64,
    ) -> f64;
    fn interaction_ranges(
        data: Option<&GameData>,
        inventory: &PlayerInventory,
        game_mode: GameMode,
    ) -> (f64, f64);
    fn adventure_allows(
        data: &GameData,
        level: Option<&Level>,
        component: Option<&[u8]>,
        pos: BlockPos,
    ) -> bool;
    fn mob_bucket_kind(id: ItemId) -> Option<Kind>;
    fn mob_bucket_sound(kind: Kind) -> &'static str;
    fn release_mob(level: &mut Level, kind: Kind, stack: &ItemStack, pos: BlockPos);
    fn play_fire_charge_sound(level: &mut Level, pos: BlockPos);
}
