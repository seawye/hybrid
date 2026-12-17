use crate::item::ItemStack;
use crate::output::LootVehicleDrop;
use crate::state::context::{Env, MobContext};
use crate::state::damage::DamageSource;
use crate::state::hooks::GameHooks;
use crate::state::minecart::{MinecartData, MinecartKind};
use crate::state::mob::animal::Interaction;
use crate::state::{Entities, Level};
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::{EntityId, NetworkIds, Rotation};

pub(crate) trait MinecartActions {
    fn container_signal(m: &MinecartData) -> i32;
    fn destroy_with_loot(level: &mut Level, d: LootVehicleDrop);
    fn dispense(
        level: &mut Level,
        kind: MinecartKind,
        dispenser: BlockPos,
        facing: Direction,
        stack: &mut ItemStack,
    ) -> bool;
    fn block_collision(
        hooks: &dyn GameHooks,
        level: &Level,
        ents: &Entities,
        id: EntityId,
        pos: Vec3,
        delta: Vec3,
        movement: Vec3,
    );
    fn hopper_suck(level: &mut Level, id: EntityId, pos: Vec3);
    fn minecart_hurt(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: DamageSource,
        amount: f32,
    ) -> bool;
    fn minecart_interact(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
        target: EntityId,
        hand: Hand,
        sneaking: bool,
    ) -> Interaction;
    fn push_by(ents: &mut Entities, cart: EntityId, other: EntityId);
    fn open_container(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
        target: EntityId,
    );
    fn passenger_height(ents: &Entities, passenger: EntityId) -> f64;
    fn minecart_spawn(
        ents: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        rot: Rotation,
        data: MinecartData,
    ) -> EntityId;
}
