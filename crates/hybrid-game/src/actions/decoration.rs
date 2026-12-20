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

pub(crate) trait ArmorStand {
    fn after_spawn(ents: &mut Entities, id: EntityId);
    fn apply_entity_data_component(
        game_data: Option<&GameData>,
        ents: &mut Entities,
        id: EntityId,
        stack: &ItemStack,
    );
    fn stand_attackable(m: &MobData) -> bool;
    fn can_dispenser_equip(m: &MobData, stack: &ItemStack) -> Option<EquipmentSlot>;
    fn stand_dimensions(m: &MobData) -> Option<Dimensions>;
    fn stand_encode_data(w: &mut DataWriter<'_>, m: &MobData);
    fn stand_hurt(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: &DamageSource,
        amount: f32,
    ) -> bool;
    fn is_marker(m: &MobData) -> bool;
    fn is_stand(kind: Kind) -> bool;
    fn stand_load(m: &mut MobData, tag: &Compound);
    fn stand_moves(m: &MobData, no_gravity: bool) -> bool;
    fn push_minecarts(ents: &mut Entities, id: EntityId);
    fn stand_save(m: &MobData, out: &mut Compound);
    fn spawn_stand(
        level: &mut Level,
        pos: Vec3,
        yaw: f32,
        stack: &ItemStack,
        reason: u32,
    ) -> EntityId;
    fn stand_state(m: &MobData) -> Option<&crate::state::decoration::stand::State>;
    fn stand_state_mut(m: &mut MobData) -> &mut crate::state::decoration::stand::State;
    fn tick_head_turn(m: &mut MobData, y_rot: f32) -> f32;
}

pub(crate) trait DecorationActions {
    fn break_in_level(level: &mut Level, id: EntityId);
    fn custom_name(ents: &Entities, id: EntityId) -> Option<&[u8]>;
    fn decoration_data_2d(d: Direction) -> i32;
    fn is_display_kind(kind: EntityTypeId) -> bool;
    fn comparator_frame(level: &Level, pos: BlockPos, direction: Direction) -> Option<i32>;
    fn sound_id(name: &str) -> u16;
    fn decoration_hurt(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: &DamageSource,
        amount: f32,
    ) -> bool;
    fn is_decor_kind(kind: EntityTypeId) -> bool;
    fn decoration_load(
        seeds: &Seeds,
        tag: &Compound,
        seed: Option<i64>,
    ) -> Option<(EntityTypeId, LoadedEntity, Decor, EntityFlags)>;
    fn decoration_save(ents: &Entities, id: EntityId) -> Option<Compound>;
    #[allow(
        clippy::too_many_arguments,
        reason = "mirror the split borrows of world state in the gameplay function"
    )]
    fn decoration_spawn(
        data: Option<&GameData>,
        ents: &mut Entities,
        network_ids: &NetworkIds,
        kind: EntityTypeId,
        uuid: u128,
        pos: Vec3,
        rot: Rotation,
        decor: Decor,
    ) -> EntityId;
    fn spawn_item(
        env: &mut Env<'_>,
        pos: Vec3,
        stack: ItemStack,
        dropper: Option<(u128, EntityTypeId)>,
    );
    fn decoration_ticks(kind: EntityTypeId) -> bool;
}
