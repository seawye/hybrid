use crate::actions::{ArmorStand, DecorationActions, Game};
use crate::entity_data::DataWriter;
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob_kind::Kind;
use crate::seeds::Seeds;
use crate::state::context::{Env, MobContext};
use crate::state::damage::DamageSource;
use crate::state::decoration::Decor;
use crate::state::mob::entity_nbt::LoadedEntity;
use crate::state::{Entities, Level, MobData};
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_data::entity::EntityTypeId;
use hybrid_gamedata::GameData;
use hybrid_nbt::Compound;
use hybrid_world::entity::{Dimensions, EntityFlags, EntityId, NetworkIds, Rotation};

impl ArmorStand for Game {
    #[inline(always)]
    fn after_spawn(ents: &mut Entities, id: EntityId) {
        crate::decoration::stand::after_spawn(ents, id);
    }
    #[inline(always)]
    fn apply_entity_data_component(
        game_data: Option<&GameData>,
        ents: &mut Entities,
        id: EntityId,
        stack: &ItemStack,
    ) {
        crate::decoration::stand::apply_entity_data_component(game_data, ents, id, stack);
    }
    #[inline(always)]
    fn stand_attackable(m: &MobData) -> bool {
        crate::decoration::stand::attackable(m)
    }
    #[inline(always)]
    fn can_dispenser_equip(m: &MobData, stack: &ItemStack) -> Option<EquipmentSlot> {
        crate::decoration::stand::can_dispenser_equip(m, stack)
    }
    #[inline(always)]
    fn stand_dimensions(m: &MobData) -> Option<Dimensions> {
        crate::decoration::stand::dimensions(m)
    }
    #[inline(always)]
    fn stand_encode_data(w: &mut DataWriter<'_>, m: &MobData) {
        crate::decoration::stand::encode_data(w, m);
    }
    #[inline(always)]
    fn stand_hurt(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: &DamageSource,
        amount: f32,
    ) -> bool {
        crate::decoration::stand::hurt(level, ents, env, cx, id, source, amount)
    }
    #[inline(always)]
    fn is_marker(m: &MobData) -> bool {
        crate::decoration::stand::is_marker(m)
    }
    #[inline(always)]
    fn is_stand(kind: Kind) -> bool {
        crate::decoration::is_stand(kind)
    }
    #[inline(always)]
    fn stand_load(m: &mut MobData, tag: &Compound) {
        crate::decoration::stand::load(m, tag);
    }
    #[inline(always)]
    fn stand_moves(m: &MobData, no_gravity: bool) -> bool {
        crate::decoration::stand::moves(m, no_gravity)
    }
    #[inline(always)]
    fn push_minecarts(ents: &mut Entities, id: EntityId) {
        crate::decoration::stand::push_minecarts(ents, id);
    }
    #[inline(always)]
    fn stand_save(m: &MobData, out: &mut Compound) {
        crate::decoration::stand::save(m, out);
    }
    #[inline(always)]
    fn spawn_stand(
        level: &mut Level,
        pos: Vec3,
        yaw: f32,
        stack: &ItemStack,
        reason: u32,
    ) -> EntityId {
        crate::decoration::stand::spawn_stand(level, pos, yaw, stack, reason)
    }
    #[inline(always)]
    fn stand_state(m: &MobData) -> Option<&crate::state::decoration::stand::State> {
        crate::decoration::stand::state(m)
    }
    #[inline(always)]
    fn stand_state_mut(m: &mut MobData) -> &mut crate::state::decoration::stand::State {
        crate::decoration::stand::state_mut(m)
    }
    #[inline(always)]
    fn tick_head_turn(m: &mut MobData, y_rot: f32) -> f32 {
        crate::decoration::stand::tick_head_turn(m, y_rot)
    }
}

impl DecorationActions for Game {
    #[inline(always)]
    fn break_in_level(level: &mut Level, id: EntityId) {
        crate::decoration::break_in_level(level, id);
    }
    #[inline(always)]
    fn custom_name(ents: &Entities, id: EntityId) -> Option<&[u8]> {
        crate::decoration::custom_name(ents, id)
    }
    #[inline(always)]
    fn decoration_data_2d(d: Direction) -> i32 {
        crate::decoration::data_2d(d)
    }
    #[inline(always)]
    fn is_display_kind(kind: EntityTypeId) -> bool {
        crate::decoration::display::is_display_kind(kind)
    }
    #[inline(always)]
    fn comparator_frame(level: &Level, pos: BlockPos, direction: Direction) -> Option<i32> {
        crate::decoration::hanging::comparator_frame(level, pos, direction)
    }
    #[inline(always)]
    fn sound_id(name: &str) -> u16 {
        crate::decoration::hanging::sound_id(name)
    }
    #[inline(always)]
    fn decoration_hurt(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: &DamageSource,
        amount: f32,
    ) -> bool {
        crate::decoration::hurt(level, ents, env, cx, id, source, amount)
    }
    #[inline(always)]
    fn is_decor_kind(kind: EntityTypeId) -> bool {
        crate::decoration::is_decor_kind(kind)
    }
    #[inline(always)]
    fn decoration_load(
        seeds: &Seeds,
        tag: &Compound,
        seed: Option<i64>,
    ) -> Option<(EntityTypeId, LoadedEntity, Decor, EntityFlags)> {
        crate::decoration::load(seeds, tag, seed)
    }
    #[inline(always)]
    fn decoration_save(ents: &Entities, id: EntityId) -> Option<Compound> {
        crate::decoration::save(ents, id)
    }
    #[inline(always)]
    fn decoration_spawn(
        data: Option<&GameData>,
        ents: &mut Entities,
        network_ids: &NetworkIds,
        kind: EntityTypeId,
        uuid: u128,
        pos: Vec3,
        rot: Rotation,
        decor: Decor,
    ) -> EntityId {
        crate::decoration::spawn(data, ents, network_ids, kind, uuid, pos, rot, decor)
    }
    #[inline(always)]
    fn spawn_item(
        env: &mut Env<'_>,
        pos: Vec3,
        stack: ItemStack,
        dropper: Option<(u128, EntityTypeId)>,
    ) {
        crate::decoration::spawn_item(env, pos, stack, dropper);
    }
    #[inline(always)]
    fn decoration_ticks(kind: EntityTypeId) -> bool {
        crate::decoration::ticks(kind)
    }
}
