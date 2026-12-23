//! What breaking blocks drops (`Block.dropResources`, `Entity.spawnAtLocation`) and how item
//! entities enter the level (`new ItemEntity` + `addFreshEntity`).

use crate::actions::{BlockNbt, Game};

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::{BlockId, BlockState};
use hybrid_world::entity::EntityId;

use crate::item::ItemStack;
use crate::loot::BlockLootContext;
use crate::loot::RollLoot as _;
use crate::state::Level;
use crate::state::item_entity::ItemData;

/// `Block.dropResources(state, level, pos, blockEntity, breaker, tool)` without a tool: the
/// block's loot at `pos`, if the `doTileDrops` game rule allows. Player breaks evaluate the
/// loot with their tool in [`crate::player::play`].
pub fn drop_resources(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    breaker: Option<EntityId>,
) {
    drop_resources_by(level, pos, state, breaker, None);
}

/// [`drop_resources`] of a block broken by the block at `source` (a fluid, a piston):
/// `BLOCK_BREAK_BLOCK` (Paper's `BlockBreakBlockEvent`) lets plugins change the drops.
pub fn drop_resources_by(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    breaker: Option<EntityId>,
    source: Option<BlockPos>,
) {
    let level_data = level.game_data_arc().cloned();
    let Some(data) = level_data.as_deref() else {
        return;
    };
    let tool = ItemStack::EMPTY;
    let Some(state) = loot_state(level, pos, state) else {
        return;
    };
    // `BeehiveBlock.getDrops`: a hive broken by TNT, a creeper or the wither lets its bees out.
    if state.block().info().kind == hybrid_data::block::BlockKind::BeehiveBlock {
        super::beehive::exploded(level, pos, state, breaker);
    }
    let mut stacks = Vec::new();
    // `LootContext.Builder.create`: the table's random sequence, else the level random.
    let mut random = level.lend_random();
    block_loot(
        level,
        pos,
        state,
        &tool,
        (breaker, breaker.is_some()),
        data,
        &mut random,
        &mut stacks,
    );
    level.restore_random(random);
    if let Some(source) = source
        && let Some(ev) =
            super::hook_events::fire(level, crate::hooks::EventKind::BlockBreakBlock, |base| {
                crate::hooks::Event {
                    pos,
                    state: Some(state),
                    from: crate::hooks::Place {
                        pos: [
                            f64::from(source.x),
                            f64::from(source.y),
                            f64::from(source.z),
                        ],
                        ..crate::hooks::Place::default()
                    },
                    item: crate::hooks::items_snbt(&stacks),
                    ..base
                }
            })
        && let Some(drops) = crate::hooks::drops_out(&ev)
    {
        stacks = drops;
    }
    if let Some(hooks) = level.hooks_for(crate::hooks::EventKind::BlockDrop) {
        let player = breaker
            .filter(|&b| level.entities.player(b).is_some())
            .and_then(|b| level.entities.store.get(b).map(|e| e.uuid()))
            .unwrap_or(0);
        let mut drops = BreakDrops::new(true, false);
        for stack in stacks {
            pop_into(level, pos, stack, &mut drops);
        }
        let xp = super::break_hooks::break_experience(level, state, &tool);
        let mut ev = drops.event(level, player, pos, state, xp);
        hooks.event_level(&mut crate::hooks::LentLevel::with_entities(level), &mut ev);
        drops.finish(level, pos, &ev);
        if !ev.cancelled {
            let xp = crate::hooks::experience_value(ev.value);
            super::break_hooks::spawn_after_break_with(level, state, pos, &tool, xp);
        }
        return;
    }
    for stack in stacks {
        pop_resource(level, pos, stack);
    }
    super::break_hooks::spawn_after_break(level, state, pos, &tool, true);
}

/// `Block.getDrops(state, level, pos, blockEntity, breaker, tool)`: the loot of `state` at `pos`
/// broken with `tool` by `breaker` into `out`, from the table's random sequence, else from
/// `random`. Changes nothing in the level but that sequence.
#[allow(
    clippy::too_many_arguments,
    reason = "the parameters of Vanilla's getDrops plus the game data and the random"
)]
pub fn block_loot(
    level: &Level,
    pos: BlockPos,
    state: BlockState,
    tool: &ItemStack,
    (breaker, breaker_present): (Option<EntityId>, bool),
    data: &hybrid_gamedata::GameData,
    random: &mut dyn crate::loot::LootRandom,
    out: &mut Vec<ItemStack>,
) {
    let entity = level.block_entity(pos);
    let kept = level.block_entities.kept_components(pos);
    let components = |id: u16| entity.and_then(|e| Game::collect_component_with(e, kept, id));
    let block_entity_nbt = || entity.map(|e| Game::save_full(e, kept, state, pos));
    let enchantment_level = |name: &str| data.enchantment_level(tool, name);
    let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let world = crate::loot::LevelLootWorld::of(level, &level.entities, breaker);
    let loot = BlockLootContext {
        state,
        tool,
        enchantment_level: &enchantment_level,
        item_in_tag: &item_in_tag,
        explosion_radius: None,
        this_present: breaker_present,
        entity: None,
        block_entity: Some(&components),
        this_entity: breaker,
        origin: Some(Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        )),
        block_entity_nbt: Some(&block_entity_nbt),
        world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
    };
    data.loot.roll_block(level, pos, &loot, random, out);
}

/// `spawnDestroyParticles`: `LevelEvent.PARTICLES_DESTROY_BLOCK` (the straw bed sends its
/// particles without the break sound).
pub fn destroy_particles(level: &mut Level, pos: BlockPos, state: BlockState) {
    if state.block() == hybrid_data::block::ids::STRAW_BED {
        level.level_event(None, 2014, pos, i32::from(state.0));
    } else {
        level.level_event(None, 2001, pos, i32::from(state.0));
    }
}

/// A plugin's natural break of the block at `pos` (Bukkit's `Block.breakNaturally`): the break
/// effects if `effects`, the loot rolled with `tool` by `breaker` and its experience if
/// `drop` (and `experience`), no drop event; then the block becomes the fluid it holds.
/// Whether the block changed (air does not).
pub fn break_naturally(
    level: &mut Level,
    pos: BlockPos,
    tool: &ItemStack,
    breaker: Option<EntityId>,
    drop: bool,
    experience: bool,
    effects: bool,
) -> bool {
    let level_data = level.game_data_arc().cloned();
    let state = level.block(pos);
    if state.is_air() {
        return false;
    }
    if effects {
        destroy_particles(level, pos, state);
    }
    if drop
        && let Some(data) = level_data.as_deref()
        && let Some(loot) = loot_state(level, pos, state)
    {
        let mut stacks = Vec::new();
        let mut random = level.lend_random();
        block_loot(
            level,
            pos,
            loot,
            tool,
            (breaker, breaker.is_some()),
            data,
            &mut random,
            &mut stacks,
        );
        level.restore_random(random);
        for stack in stacks {
            pop_resource(level, pos, stack);
        }
        super::break_hooks::spawn_after_break(level, state, pos, tool, experience);
    }
    let fluid = level.fluid(pos);
    let destroyed = level.set_block(pos, fluid.block_state(), crate::update::ALL);
    if destroyed {
        let context = crate::output::GameEventContext::with_state(breaker, state);
        level.game_event_block(crate::game_events::events().block_destroy, pos, context);
    }
    destroyed
}

/// The state whose loot `state` at `pos` drops: `MovingPistonBlock.getDrops` rolls the moved
/// state of its block entity (nothing without one).
fn loot_state(level: &Level, pos: BlockPos, state: BlockState) -> Option<BlockState> {
    if state.block() != hybrid_data::block::ids::MOVING_PISTON {
        return Some(state);
    }
    match level.block_entity(pos) {
        Some(crate::state::level::block_entity::BlockEntity::MovingPiston(piston)) => {
            Some(piston.moved_state)
        }
        _ => None,
    }
}

/// `BlockState.getDrops` of a block an explosion destroys (`onExplosionHit`): its loot without
/// a tool, with the explosion radius for `explosion_decay` when the blocks decay. The loot
/// is rolled whether or not blocks drop (`popResource` checks that).
pub fn explosion_loot(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    radius: Option<f32>,
    source: Option<EntityId>,
    out: &mut Vec<ItemStack>,
) {
    let level_data = level.game_data_arc().cloned();
    let Some(data) = level_data.as_deref() else {
        return;
    };
    let tool = ItemStack::EMPTY;
    let Some(state) = loot_state(level, pos, state) else {
        return;
    };
    let entity = level.block_entity(pos).cloned();
    let kept = level.block_entities.kept_components(pos).cloned();
    let components = |id: u16| {
        entity
            .as_ref()
            .and_then(|e| Game::collect_component_with(e, kept.as_ref(), id))
    };
    let block_entity_nbt = || {
        entity
            .as_ref()
            .map(|e| Game::save_full(e, None, state, pos))
    };
    let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let mut random = std::mem::replace(level.random(), LegacyRandom::new(0));
    {
        let world = crate::loot::LevelLootWorld::of(level, &level.entities, source);
        let loot = BlockLootContext {
            state,
            tool: &tool,
            enchantment_level: &|_| 0,
            item_in_tag: &item_in_tag,
            explosion_radius: radius,
            this_present: source.is_some(),
            entity: None,
            block_entity: Some(&components),
            this_entity: source,
            origin: Some(Vec3::new(
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.5,
                f64::from(pos.z) + 0.5,
            )),
            block_entity_nbt: Some(&block_entity_nbt),
            world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
        };
        data.loot.roll_block(level, pos, &loot, &mut random, out);
    }
    *level.random() = random;
}

/// Item spawns belonging to one player break, before the drop event. No capture is
/// installed on the world, so independent writes and neighbour drops cannot join it.
///
/// The item entities are made as the block drops them, but join the world only after the event
/// ([`Self::finish`]): until then they are in `Entities::unadded`, where handlers read and
/// change them. Every way out of the break ends in `finish` or [`Self::release`].
#[derive(Default)]
pub(crate) struct BreakDrops {
    pub(crate) suppressed: bool,
    pub(crate) snapshot: String,
    notify: bool,
    /// The drops of a level that keeps no entities.
    pub(crate) stacks: Vec<ItemStack>,
    made: Vec<EntityId>,
}

impl BreakDrops {
    pub(crate) fn new(notify: bool, suppressed: bool) -> Self {
        Self {
            suppressed,
            notify,
            ..Self::default()
        }
    }

    pub(crate) fn capturing(&self) -> bool {
        self.notify || self.suppressed
    }

    pub(crate) fn spawn(
        &mut self,
        level: &mut Level,
        at: Vec3,
        stack: ItemStack,
        velocity: Option<Vec3>,
        delay: i16,
    ) {
        if self.suppressed || stack.is_empty() {
            return;
        }
        if self.notify {
            let (uuid, y_rot, motion, random) = crate::seeds::new_item_entity(&level.seeds);
            let network_id = level.network_ids().next();
            let id = level.entities.make_item(
                network_id,
                uuid,
                at,
                velocity.unwrap_or(motion),
                y_rot,
                ItemData::new(stack, delay, None, random),
            );
            level.entities.unadded.push(id);
            self.made.push(id);
        } else {
            spawn_item_moving(level, at, stack, velocity, delay, None);
        }
    }

    /// The `BLOCK_DROP` event of these drops: the stacks and their item entities, one for one.
    pub(crate) fn event(
        &mut self,
        level: &Level,
        player: u128,
        pos: BlockPos,
        state: BlockState,
        experience: i32,
    ) -> crate::hooks::Event {
        let entities = &level.entities;
        self.made.retain(|&id| entities.item(id).is_some());
        let uuid = |&id: &EntityId| entities.store.get(id).map_or(0, |e| e.uuid());
        let made = self.made.iter().filter_map(|&id| entities.item(id));
        let stacks = made.map(|item| &*item.stack).chain(&self.stacks);
        crate::hooks::Event {
            player,
            pos,
            state: Some(state),
            text: std::mem::take(&mut self.snapshot),
            item: crate::hooks::items_snbt(stacks),
            value: i64::from(experience),
            entities: self.made.iter().map(uuid).collect(),
            ..crate::hooks::Event::new(crate::hooks::EventKind::BlockDrop)
        }
    }

    /// Adds the item entities the handlers of `ev` left to the world: not those of a cancelled
    /// event, those a handler removed or took off the list (`text_out`, one `0` or `1` each).
    /// A new list of stacks (`item_out`) replaces the stacks of the ones left, in order.
    pub(crate) fn finish(self, level: &mut Level, pos: BlockPos, ev: &crate::hooks::Event) {
        let add = match &ev.text_out {
            Some(crate::hooks::NewText::Plain(add)) => add.as_bytes(),
            _ => &[],
        };
        let mut stacks = crate::hooks::drops_out(ev).map(Vec::into_iter);
        for (i, &id) in self.made.iter().enumerate() {
            let there = level.entities.item(id).is_some();
            let mut keep = there && !ev.cancelled && add.get(i) != Some(&b'0');
            if keep && let Some(stacks) = &mut stacks {
                let stack = stacks.next();
                keep = stack.is_some();
                if let (Some(stack), Some(item)) = (stack, level.entities.item_mut(id))
                    && *item.stack != stack
                {
                    *item.stack = stack;
                }
            }
            Self::settle(level, id, keep);
        }
        if ev.cancelled {
            return;
        }
        for stack in stacks.into_iter().flatten() {
            pop_resource(level, pos, stack);
        }
    }

    /// Adds the item entities to the world without the event.
    pub(crate) fn release(self, level: &mut Level) {
        for id in self.made {
            Self::settle(level, id, true);
        }
    }

    /// Ends the wait of the item entity `id`: it joins the world or goes unannounced. Nothing
    /// for one a handler removed.
    fn settle(level: &mut Level, id: EntityId, keep: bool) {
        level.entities.unadded.retain(|&other| other != id);
        let Some(item) = level.entities.item(id) else {
            return;
        };
        if keep && !item.stack.is_empty() {
            crate::gameplay_actions::added_to_world(&level.entities, id);
            level.spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, 0);
        } else {
            level.entities.despawn_unspawned(id);
        }
    }
}

/// `Block.popResource(level, pos, stack)`: the stack as an item entity around the block's
/// centre.
pub fn pop_resource(level: &mut Level, pos: BlockPos, stack: ItemStack) {
    pop_into(level, pos, stack, &mut BreakDrops::default());
}

pub(crate) fn pop_into(level: &mut Level, pos: BlockPos, stack: ItemStack, drops: &mut BreakDrops) {
    let half_height = 0.125;
    let x = f64::from(pos.x) + 0.5 + (level.random().next_double() * 0.5 - 0.25);
    let y = f64::from(pos.y) + 0.5 + (level.random().next_double() * 0.5 - 0.25) - half_height;
    let z = f64::from(pos.z) + 0.5 + (level.random().next_double() * 0.5 - 0.25);
    // The position is drawn either way; empty stacks and the `block_drops` rule only stop the
    // item entity.
    if stack.is_empty() || !level.settings.block_drops {
        return;
    }
    drops.spawn(level, Vec3::new(x, y, z), stack, None, 10);
}

/// `spawnAtLocation(level, block)`: the item of `block` as an item entity at `pos`.
pub fn spawn_block_item(level: &mut Level, pos: Vec3, block: BlockId) {
    let item = block.info().item;
    if item == u16::MAX || item == 0 {
        return;
    }
    spawn_item_moving(level, pos, ItemStack::new(item, 1), None, 10, None);
}

/// Adds an item entity with `pickup_delay` ticks before it can be picked up and the UUID of
/// its thrower.
pub fn spawn_item(
    level: &mut Level,
    pos: Vec3,
    stack: ItemStack,
    velocity: Vec3,
    pickup_delay: i16,
    thrower: Option<u128>,
) -> Option<EntityId> {
    spawn_item_moving(level, pos, stack, Some(velocity), pickup_delay, thrower)
}

/// [`spawn_item`] with `new ItemEntity(level, x, y, z, stack)`'s random velocity if `velocity`
/// is `None`. The item draws its yaw, then the velocity, from its own random.
pub fn spawn_item_moving(
    level: &mut Level,
    pos: Vec3,
    stack: ItemStack,
    velocity: Option<Vec3>,
    pickup_delay: i16,
    thrower: Option<u128>,
) -> Option<EntityId> {
    if stack.is_empty() {
        return None;
    }
    // The `ItemEntity` constructor draws `bobOffs`, the yaw and the motion from the item's own
    // random (seeded from the entity seed stream).
    let (uuid, y_rot, motion, item_random) = crate::seeds::new_item_entity(&level.seeds);
    let velocity = velocity.unwrap_or(motion);
    add_item(
        level,
        (uuid, y_rot, item_random),
        pos,
        stack,
        velocity,
        pickup_delay,
        thrower,
    )
}

/// [`spawn_item`] with `new ItemEntity(level, x, y, z, stack, dx, dy, dz)`, which draws no
/// motion from the item's own random (`Block.popResourceFromFace`, a goat's horn).
pub fn spawn_item_with_motion(
    level: &mut Level,
    pos: Vec3,
    stack: ItemStack,
    velocity: Vec3,
    pickup_delay: i16,
) -> Option<EntityId> {
    if stack.is_empty() {
        return None;
    }
    let new = crate::seeds::new_item_entity_with_motion(&level.seeds);
    add_item(level, new, pos, stack, velocity, pickup_delay, None)
}

/// Adds the item entity `(uuid, y_rot, random state)`.
fn add_item(
    level: &mut Level,
    (uuid, y_rot, item_random): (u128, f32, i64),
    pos: Vec3,
    stack: ItemStack,
    velocity: Vec3,
    pickup_delay: i16,
    thrower: Option<u128>,
) -> Option<EntityId> {
    let network_id = level.network_ids().next();
    let id = level.entities.spawn_item(
        network_id,
        uuid,
        pos,
        velocity,
        y_rot,
        ItemData::new(stack, pickup_delay, thrower, item_random),
    );
    level
        .spawned(id, crate::hooks::codes::spawn_reason::DEFAULT, 0)
        .then_some(id)
}
