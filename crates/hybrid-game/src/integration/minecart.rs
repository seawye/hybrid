use crate::actions::{Game, MinecartActions};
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

impl MinecartActions for Game {
    #[inline(always)]
    fn container_signal(m: &MinecartData) -> i32 {
        crate::minecart::container_signal(m)
    }
    #[inline(always)]
    fn destroy_with_loot(level: &mut Level, d: LootVehicleDrop) {
        crate::minecart::destroy_with_loot(level, d);
    }
    #[inline(always)]
    fn dispense(
        level: &mut Level,
        kind: MinecartKind,
        dispenser: BlockPos,
        facing: Direction,
        stack: &mut ItemStack,
    ) -> bool {
        crate::minecart::dispense(level, kind, dispenser, facing, stack)
    }
    #[inline(always)]
    fn block_collision(
        hooks: &dyn GameHooks,
        level: &Level,
        ents: &Entities,
        id: EntityId,
        pos: Vec3,
        delta: Vec3,
        movement: Vec3,
    ) {
        crate::minecart::hooks::block_collision(hooks, level, ents, id, pos, delta, movement);
    }
    #[inline(always)]
    fn hopper_suck(level: &mut Level, id: EntityId, pos: Vec3) {
        crate::minecart::hopper_suck(level, id, pos);
    }
    #[inline(always)]
    fn minecart_hurt(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        id: EntityId,
        source: DamageSource,
        amount: f32,
    ) -> bool {
        crate::minecart::hurt(ents, env, cx, id, source, amount)
    }
    #[inline(always)]
    fn minecart_interact(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
        target: EntityId,
        hand: Hand,
        sneaking: bool,
    ) -> Interaction {
        crate::minecart::interact(ents, env, cx, player, target, hand, sneaking)
    }
    #[inline(always)]
    fn push_by(ents: &mut Entities, cart: EntityId, other: EntityId) {
        crate::minecart::push_by(ents, cart, other);
    }
    #[inline(always)]
    fn open_container(
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        player: EntityId,
        target: EntityId,
    ) {
        crate::minecart::open_container(ents, env, cx, player, target);
    }
    #[inline(always)]
    fn passenger_height(ents: &Entities, passenger: EntityId) -> f64 {
        crate::minecart::passenger_height(ents, passenger)
    }
    #[inline(always)]
    fn minecart_spawn(
        ents: &mut Entities,
        network_ids: &NetworkIds,
        uuid: u128,
        pos: Vec3,
        rot: Rotation,
        data: MinecartData,
    ) -> EntityId {
        crate::minecart::spawn(ents, network_ids, uuid, pos, rot, data)
    }
}
