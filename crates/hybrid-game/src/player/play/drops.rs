//! Dropping block resources and thrown items into the level.

use super::{Actor, PlayContext};
use crate::inventory::Drop;
use crate::item::ItemStack;
use crate::loot::BlockLootContext;
use crate::loot::RollLoot as _;
use crate::player::world::PlayLevel;
pub use hybrid_base::block_pos_of;
use hybrid_base::math::{cos, sin};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::names;

/// The world's random source as the enchantment effects draw from it.
impl hybrid_gamedata::enchant::FloatRandom for LevelRandom<'_> {
    fn next_float(&mut self) -> f32 {
        self.0.random_float()
    }
    fn next_gaussian(&mut self) -> f64 {
        self.0.random_gaussian()
    }
}

/// `Block.dropResources` + `popResource`: loot table drops as item entities.
pub(super) fn drop_resources(
    ctx: &mut PlayContext<'_>,
    state: BlockState,
    pos: BlockPos,
    tool: &ItemStack,
    entity: Option<&crate::level::BlockEntity>,
    kept: Option<&hybrid_nbt::Compound>,
    drops: &mut crate::block::drops::BreakDrops,
) {
    let mut stacks = Vec::new();
    {
        let data = ctx.data;
        let enchantment_level = |name: &str| data.enchantment_level(tool, name);
        let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
        let components = |id: u16| {
            entity.and_then(|e| crate::level::block_entity::collect_component_with(e, kept, id))
        };
        let block_entity_nbt =
            || entity.map(|e| crate::level::block_entity::save_full(e, kept, state, pos));
        let breaker = ctx.actor.entity;
        let loot = BlockLootContext {
            state,
            tool,
            enchantment_level: &enchantment_level,
            item_in_tag: &item_in_tag,
            explosion_radius: None,
            this_present: true,
            entity: None,
            block_entity: Some(&components),
            this_entity: breaker,
            origin: Some(hybrid_base::Vec3::new(
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.5,
                f64::from(pos.z) + 0.5,
            )),
            block_entity_nbt: Some(&block_entity_nbt),
            world: None,
        };
        // `LootContext.Builder.create`: the table's random sequence, else the level random;
        // with the level, `location_check` sees the blocks around.
        if let Some(level) = ctx.level.level_mut() {
            let mut random = level.lend_random();
            {
                let world = crate::loot::LevelLootWorld::of(level, &level.entities, breaker);
                let loot = BlockLootContext {
                    world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
                    ..loot
                };
                data.loot
                    .roll_block(level, pos, &loot, &mut random, &mut stacks);
            }
            level.restore_random(random);
        } else if let (Some(key), Some(sequences)) = (
            data.loot.block_sequence(state),
            ctx.level.random_sequences(),
        ) {
            let mut sequences = sequences
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            data.loot
                .block_drops(Some(ctx.data), &loot, sequences.get(key), &mut stacks);
        } else {
            let mut rng = LevelRandom(&mut *ctx.level);
            data.loot
                .block_drops(Some(ctx.data), &loot, &mut rng, &mut stacks);
        }
    }
    for stack in stacks {
        if let Some(level) = ctx.level.level_mut() {
            crate::block::drops::pop_into(level, pos, stack, drops);
        } else if drops.capturing() {
            drops.stacks.push(stack);
        } else {
            pop_resource(ctx.level, pos, stack);
        }
    }
}

/// The world's random source for loot rolls.
pub(super) struct LevelRandom<'a>(pub(super) &'a mut dyn PlayLevel);

impl crate::loot::LootRandom for LevelRandom<'_> {
    fn next_int(&mut self, bound: i32) -> i32 {
        self.0.random_int(bound.max(1))
    }

    fn next_float(&mut self) -> f32 {
        self.0.random_float()
    }
}

/// `Block.popResource`.
pub fn pop_resource(level: &mut dyn PlayLevel, pos: BlockPos, stack: ItemStack) {
    if let Some(level) = level.level_mut() {
        crate::block::drops::pop_resource(level, pos, stack);
        return;
    }
    if stack.is_empty() {
        return;
    }
    let half_height = 0.125;
    let offset = |level: &mut dyn PlayLevel| level.random_double() * 0.5 - 0.25;
    let x = f64::from(pos.x) + 0.5 + offset(level);
    let y = f64::from(pos.y) + 0.5 + offset(level) - half_height;
    let z = f64::from(pos.z) + 0.5 + offset(level);
    let velocity = Vec3::new(
        level.random_double() * 0.2 - 0.1,
        0.2,
        level.random_double() * 0.2 - 0.1,
    );
    level.spawn_item(Vec3::new(x, y, z), stack, velocity, 10, None);
}

/// `LivingEntity.createItemStackToDrop(stack, false, thrown)`: a stack thrown from the eye
/// position in look direction.
///
/// `random` is the player's own random (`Survival::random`).
pub fn throw_item(
    level: &mut dyn PlayLevel,
    actor: &Actor,
    drop: Drop,
    random: &mut hybrid_base::random::LegacyRandom,
) {
    if drop.stack.is_empty() {
        return;
    }
    let (from, velocity) = throw_motion(
        actor.pos,
        actor.eye_height,
        actor.y_rot,
        actor.x_rot,
        random,
    );
    let thrower = drop.thrown.then_some(actor.uuid);
    level.spawn_item(from, drop.stack, velocity, 40, thrower);
}

/// [`throw_item`] of a stack the player throws while a plugin listens to `PLAYER_DROP_ITEM`
/// (Bukkit's `PlayerDropItemEvent`): the item entity is made and the plugins see it before it
/// joins the world. Cancelled, the entity goes again and the stack comes back (`Err`).
/// An already removed entity is neither announced nor refunded.
pub fn throw_item_event(
    play: &mut PlayContext<'_>,
    actor: &Actor,
    stack: ItemStack,
) -> Result<bool, ItemStack> {
    let (Some(level), Some(survival)) = (play.level.level_mut(), play.survival.as_deref_mut())
    else {
        return Err(stack);
    };
    let (from, velocity) = throw_motion(
        actor.pos,
        actor.eye_height,
        actor.y_rot,
        actor.x_rot,
        &mut survival.random,
    );
    let (uuid, y_rot, _, item_random) = crate::seeds::new_item_entity(&level.seeds);
    let network_id = level.network_ids().next();
    let id = level.entities.spawn_item(
        network_id,
        uuid,
        from,
        velocity,
        y_rot,
        crate::item_entity::ItemData::new(stack.clone(), 40, Some(actor.uuid), item_random),
    );
    let mut ev = crate::hooks::Event {
        entity: actor.uuid,
        player: actor.uuid,
        other: uuid,
        other_type: names::entity_type::ITEM.to_owned(),
        item: crate::hooks::item_snbt(&stack),
        ..crate::hooks::Event::new(crate::hooks::EventKind::PlayerDropItem)
    };
    play.lend_event(&mut ev);
    let Some(level) = play.level.level_mut() else {
        return Ok(false);
    };
    if level
        .entities
        .store
        .get(id)
        .is_none_or(|e| e.uuid() != uuid)
    {
        return Ok(false);
    }
    if ev.cancelled {
        level.entities.despawn_unspawned(id);
        return Err(stack);
    }
    level.spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, 0);
    Ok(true)
}

/// `createItemStackToDrop(stack, false, _)`'s start position and motion for a player at `pos`
/// with eye height `eye_height` looking at `y_rot`/`x_rot`; draws from the player's own random
/// (`Entity.random`, not the level's).
pub fn throw_motion(
    pos: Vec3,
    eye_height: f64,
    y_rot: f32,
    x_rot: f32,
    r: &mut hybrid_base::random::LegacyRandom,
) -> (Vec3, Vec3) {
    let y = pos.y + eye_height - f64::from(0.3_f32);
    let deg = crate::mob::DEG_TO_RAD;
    let sin_x = sin(f64::from(x_rot * deg));
    let cos_x = cos(f64::from(x_rot * deg));
    let sin_y = sin(f64::from(y_rot * deg));
    let cos_y = cos(f64::from(y_rot * deg));
    let (dir, pow2, spread) = {
        use hybrid_base::RandomSource;
        let dir = r.next_float() * std::f32::consts::TAU;
        let pow2 = 0.02 * r.next_float();
        let spread = r.next_float() - r.next_float();
        (dir, pow2, spread)
    };
    let velocity = Vec3::new(
        f64::from(-sin_y * cos_x * 0.3)
            + hybrid_base::jmath::cos(f64::from(dir)) * f64::from(pow2),
        f64::from(-sin_x * 0.3 + 0.1 + spread * 0.1),
        f64::from(cos_y * cos_x * 0.3)
            + hybrid_base::jmath::sin(f64::from(dir)) * f64::from(pow2),
    );
    (Vec3::new(pos.x, y, pos.z), velocity)
}
