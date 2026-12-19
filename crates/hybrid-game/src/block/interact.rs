//! Smaller block interactions: flower pots (`FlowerPotBlock`), carving pumpkins
//! (`PumpkinBlock`), picking glow berries and sweet berries (`CaveVines`,
//! `SweetBerryBushBlock`), the dragon egg (`DragonEggBlock`), light blocks (`LightBlock`) and
//! copper golem statues (`CopperGolemStatueBlock`).

use crate::actions::{BlockNbt, Game, Spawn};

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::property::{AGE, BERRIES, COPPER_GOLEM_POSE, FACING, LEVEL};
use hybrid_data::block::{BlockId, BlockKind, BlockState, ids};
use hybrid_data::item::ids as items;
use hybrid_world::entity::EntityId;

use super::{BlockBehaviour, Interaction, ItemInteraction, UseContext, sound_id};
use crate::game_events::events;
use crate::item::{self, ItemStack};
use crate::output::GameEventContext;
use crate::output::SOUND_BLOCKS;
use crate::state::level::Level;
use crate::stats::{Stat, StatType};
use crate::update;

/// Fills the behaviours of this module's blocks.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    match block.info().kind {
        BlockKind::FlowerPotBlock => {
            b.use_item_on = Some(flower_pot_use_item_on);
            b.use_without_item = Some(flower_pot_use_without_item);
        }
        BlockKind::PumpkinBlock => b.use_item_on = Some(pumpkin_use_item_on),
        BlockKind::CaveVinesBlock | BlockKind::CaveVinesPlantBlock => {
            b.use_without_item = Some(|level, state, pos, ctx| {
                cave_vines_use(
                    level,
                    Some(ctx.player),
                    u32::from(!ctx.main_hand),
                    state,
                    pos,
                )
            });
        }
        BlockKind::SweetBerryBushBlock => {
            b.use_item_on = Some(sweet_berry_use_item_on);
            b.use_without_item = Some(sweet_berry_use_without_item);
        }
        BlockKind::DragonEggBlock => {
            b.use_without_item = Some(|level, state, pos, _| {
                dragon_egg_teleport(level, state, pos);
                Interaction::Success
            });
            b.attack = Some(|level, state, pos, _| dragon_egg_teleport(level, state, pos));
        }
        BlockKind::LightBlock => b.use_without_item = Some(light_use_without_item),
        BlockKind::CopperGolemStatueBlock | BlockKind::WeatheringCopperGolemStatueBlock => {
            b.use_item_on = Some(statue_use_item_on);
            // `affectNeighborsAfterRemoval`: comparators behind a block re-read the pose.
            b.affect_neighbors_after_removal = Some(|level, state, pos, _| {
                level.update_neighbour_for_output_signal(pos, state.block());
            });
        }
        _ => {}
    }
}

/// `CopperGolemStatueBlockEntity.removeStatue`: a copper golem stands where the statue was,
/// facing its way (`playSpawnSound`).
fn revive_statue(level: &mut Level, state: BlockState, pos: BlockPos) {
    use crate::mob_kind::Kind;
    use crate::state::mob::MobData;
    let y_rot = match state.get(FACING).unwrap_or(Direction::South) {
        Direction::West => 90.0,
        Direction::North => 180.0,
        Direction::East => 270.0,
        _ => 0.0,
    };
    let mut golem = MobData::new(
        Kind::CopperGolem,
        crate::seeds::new_entity_seed(&level.seeds),
    );
    golem.y_body_rot = y_rot;
    // `setCustomName(components().get(CUSTOM_NAME))`.
    golem.custom_name = level
        .block_entity(pos)
        .and_then(|e| Game::collect_component(e, hybrid_protocol::components::ids::CUSTOM_NAME));
    let at = Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y),
        f64::from(pos.z) + 0.5,
    );
    level.play_sound(
        None,
        at.x,
        at.y,
        at.z,
        sound_id("entity.copper_golem.spawn"),
        crate::output::SOUND_NEUTRAL,
        1.0,
        1.0,
    );
    let network_ids = std::sync::Arc::clone(level.network_ids_arc());
    let rot = hybrid_world::entity::Rotation {
        y_rot,
        x_rot: 0.0,
        y_head_rot: y_rot,
    };
    let id = Game::spawn_mob(
        &mut level.entities,
        &network_ids,
        crate::seeds::new_uuid(&level.seeds),
        at,
        rot,
        golem,
    );
    level.spawned(id, crate::hooks::codes::spawn_reason::TRIGGERED, 0);
}

/// The plant of a flower pot (`FlowerPotBlock.potted`), `None` for the empty pot.
fn potted_content(pot: BlockId) -> Option<BlockId> {
    let name = pot.name().strip_prefix("minecraft:potted_")?;
    let content = match name {
        "azalea_bush" => "azalea",
        "flowering_azalea_bush" => "flowering_azalea",
        other => other,
    };
    BlockId::by_name(content)
}

/// `POTTED_BY_CONTENT.get(block)`.
fn pot_of(content: BlockId) -> Option<BlockId> {
    let name = content.name().strip_prefix("minecraft:")?;
    let pot = match name {
        "azalea" => "azalea_bush",
        "flowering_azalea" => "flowering_azalea_bush",
        other => other,
    };
    BlockId::by_name(&format!("minecraft:potted_{pot}"))
        .filter(|b| b.info().kind == BlockKind::FlowerPotBlock)
}

/// `FlowerPotBlock.useItemOn`: a plant goes into an empty pot.
fn flower_pot_use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    let Some(pot) = item::item_id(stack).block().and_then(pot_of) else {
        return ItemInteraction::TryWithEmptyHand;
    };
    if potted_content(state.block()).is_some() {
        return ItemInteraction::Done(Interaction::Consume);
    }
    if let Some(hooks) = level.hooks().cloned() {
        let player = level.entities.store.get(ctx.player).map_or(0, |e| e.uuid());
        let world = crate::hooks::HookWorld::of(level);
        if !hooks.flower_pot_manipulate(world, player, pos, stack, true) {
            return ItemInteraction::Done(Interaction::Consume);
        }
    }
    level.set_block_and_update(pos, pot.default_state());
    level.game_event_at(Some(ctx.player), events().block_change, pos);
    level.award_stat(ctx.player, Stat::custom_named("minecraft:pot_flower"), 1);
    if !ctx.infinite {
        stack.shrink(1);
    }
    ItemInteraction::Done(Interaction::Success)
}

/// `FlowerPotBlock.useWithoutItem`: the plant goes to the player.
fn flower_pot_use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
) -> Interaction {
    let Some(content) = potted_content(state.block()) else {
        return Interaction::Consume;
    };
    let item = content.info().item;
    let stack = if item != u16::MAX {
        ItemStack::new(item, 1)
    } else {
        ItemStack::EMPTY
    };
    if let Some(hooks) = level.hooks().cloned() {
        let player = level.entities.store.get(ctx.player).map_or(0, |e| e.uuid());
        let world = crate::hooks::HookWorld::of(level);
        if !hooks.flower_pot_manipulate(world, player, pos, &stack, false) {
            return Interaction::Consume;
        }
    }
    if !stack.is_empty() {
        level.give_to_player(ctx.player, stack);
    }
    level.set_block_and_update(pos, ids::FLOWER_POT.default_state());
    level.game_event_at(Some(ctx.player), events().block_change, pos);
    Interaction::Success
}

/// `Block.dropFromBlockInteractLootTable`: the stacks of a `BLOCK_INTERACT` loot table with
/// the table's random sequence, else the level random.
pub(crate) fn interact_loot(level: &mut Level, table: &str, state: BlockState) -> Vec<ItemStack> {
    let level_data = level.game_data_arc().cloned();
    let Some(data) = level_data.as_deref() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let tool = ItemStack::EMPTY;
    let in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let ctx = crate::loot::BlockLootContext {
        state,
        tool: &tool,
        enchantment_level: &|_| 0,
        item_in_tag: &in_tag,
        explosion_radius: None,
        this_present: false,
        entity: None,
        block_entity: None,
        this_entity: None,
        origin: None,
        block_entity_nbt: None,
        world: None,
    };
    match data.loot.random_sequence(table) {
        Some(key) => {
            let sequences = std::sync::Arc::clone(level.random_sequences());
            let mut sequences = sequences
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            data.loot.table_drops(
                level_data.as_deref(),
                table,
                &ctx,
                sequences.get(key),
                &mut out,
            );
        }
        None => data
            .loot
            .table_drops(level_data.as_deref(), table, &ctx, level.random(), &mut out),
    }
    out
}

/// `PLAYER_SHEAR_BLOCK` (Paper's `PlayerShearBlockEvent`) before a player shears the block at
/// `pos`: `None` when a plugin cancelled it, else the drops (`drops` or what a plugin put in
/// their place).
pub(super) fn shear_block_event(
    level: &Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &ItemStack,
    drops: Vec<ItemStack>,
) -> Option<Vec<ItemStack>> {
    let Some(ev) =
        super::hook_events::fire(level, crate::hooks::EventKind::PlayerShearBlock, |base| {
            crate::hooks::Event {
                pos,
                state: Some(state),
                player: super::hook_events::uuid(level, Some(ctx.player)),
                other_item: crate::hooks::item_snbt(stack),
                item: crate::hooks::items_snbt(&drops),
                cause: u32::from(!ctx.main_hand),
                ..base
            }
        })
    else {
        return Some(drops);
    };
    if ev.cancelled {
        return None;
    }
    Some(crate::hooks::drops_out(&ev).unwrap_or(drops))
}

/// `PumpkinBlock.useItemOn`: shears carve the pumpkin and drop its seeds.
fn pumpkin_use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    if item::item_id(stack) != items::SHEARS {
        return ItemInteraction::TryWithEmptyHand;
    }
    let direction = if matches!(ctx.face, Direction::Up | Direction::Down) {
        super::redstone::direction_from_yaw(ctx.yaw).opposite()
    } else {
        ctx.face
    };
    let (sx, sz) = match direction {
        Direction::East => (1, 0),
        Direction::West => (-1, 0),
        Direction::South => (0, 1),
        Direction::North => (0, -1),
        _ => (0, 0),
    };
    let seeds_list = interact_loot(level, "minecraft:carve/pumpkin", state);
    let Some(seeds_list) = shear_block_event(level, state, pos, ctx, stack, seeds_list) else {
        return ItemInteraction::Done(Interaction::Pass);
    };
    for seeds in seeds_list {
        let at = Vec3::new(
            f64::from(pos.x) + 0.5 + f64::from(sx) * 0.65,
            f64::from(pos.y) + 0.1,
            f64::from(pos.z) + 0.5 + f64::from(sz) * 0.65,
        );
        // `new ItemEntity(...)` draws its own motion, which is replaced right away.
        let id = super::drops::spawn_item_moving(level, at, seeds, None, 0, None);
        let random = level.random();
        let vx = 0.05 * f64::from(sx) + random.next_double() * 0.02;
        let vz = 0.05 * f64::from(sz) + random.next_double() * 0.02;
        if let Some(mut e) = id.and_then(|id| level.entities.store.get_mut(id)) {
            e.set_velocity(Vec3::new(vx, 0.05, vz));
        }
    }
    level.play_block_sound(
        None,
        pos,
        sound_id("block.pumpkin.carve"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    let carved = ids::CARVED_PUMPKIN.default_state().set(FACING, direction);
    level.set_block(pos, carved, update::ALL_IMMEDIATE);
    if !ctx.infinite {
        super::hurt_used_item(level, stack, 1, ctx.player, ctx.hand_slot(), ctx.infinite);
    }
    level.game_event_at(Some(ctx.player), events().shear, pos);
    level.award_stat(ctx.player, Stat::of(StatType::Used, items::SHEARS.0), 1);
    ItemInteraction::Done(Interaction::Success)
}

/// `PLAYER_HARVEST_BLOCK` (Bukkit's `PlayerHarvestBlockEvent`) before `source` picks the
/// harvest of the block at `pos` with `hand` (0 main, 1 off): `None` when a plugin cancelled
/// it, else the harvest (`drops` or what a plugin put in its place). Fired for players only.
fn harvest_event(
    level: &Level,
    source: Option<EntityId>,
    hand: u32,
    pos: BlockPos,
    drops: Vec<ItemStack>,
) -> Option<Vec<ItemStack>> {
    // Only players: the clicking player's data is lent out of the level while its packets are
    // handled, so the entity's type tells, not the player rows.
    let is_player = |id| {
        level
            .entities
            .store
            .loc(id)
            .is_some_and(|l| l.kind == hybrid_data::entity::ids::PLAYER)
    };
    let player = super::hook_events::uuid(level, source);
    if player == 0 || !source.is_some_and(is_player) {
        return Some(drops);
    }
    let Some(ev) =
        super::hook_events::fire(level, crate::hooks::EventKind::PlayerHarvestBlock, |base| {
            crate::hooks::Event {
                pos,
                player,
                item: crate::hooks::items_snbt(&drops),
                cause: hand,
                ..base
            }
        })
    else {
        return Some(drops);
    };
    if ev.cancelled {
        return None;
    }
    Some(crate::hooks::drops_out(&ev).unwrap_or(drops))
}

/// `CaveVines.use`: ripe glow berries are picked (`hand` the player's, 0 main, 1 off).
pub fn cave_vines_use(
    level: &mut Level,
    source: Option<EntityId>,
    hand: u32,
    state: BlockState,
    pos: BlockPos,
) -> Interaction {
    if !state.flag(BERRIES) {
        return Interaction::Pass;
    }
    let harvest = interact_loot(level, "minecraft:harvest/cave_vine", state);
    let Some(harvest) = harvest_event(level, source, hand, pos, harvest) else {
        return Interaction::Pass;
    };
    for stack in harvest {
        super::drops::pop_resource(level, pos, stack);
    }
    // `Mth.randomBetween(random, 0.8F, 1.2F)`: `(1.2F - 0.8F)` is 0.40000004F.
    let pitch = level.random().next_float() * (1.2_f32 - 0.8_f32) + 0.8;
    level.play_block_sound(
        None,
        pos,
        sound_id("block.cave_vines.pick_berries"),
        SOUND_BLOCKS,
        1.0,
        pitch,
    );
    let new_state = state.set(BERRIES, false);
    level.set_block(pos, new_state, update::CLIENTS);
    level.game_event_block(
        events().block_change,
        pos,
        GameEventContext {
            source,
            affected: Some(new_state),
            owner: None,
        },
    );
    Interaction::Success
}

/// `SweetBerryBushBlock.useItemOn`: bone meal grows a bush that is not ripe.
fn sweet_berry_use_item_on(
    _: &mut Level,
    state: BlockState,
    _: BlockPos,
    _: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    if state.get(AGE) != Some(3) && item::item_id(stack) == items::BONE_MEAL {
        ItemInteraction::Pass
    } else {
        ItemInteraction::TryWithEmptyHand
    }
}

/// `SweetBerryBushBlock.useWithoutItem`: berries are picked from an older bush.
fn sweet_berry_use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
) -> Interaction {
    if state.get(AGE).unwrap_or(0) <= 1 {
        return Interaction::Pass;
    }
    let harvest = interact_loot(level, "minecraft:harvest/sweet_berry_bush", state);
    let hand = u32::from(!ctx.main_hand);
    let Some(harvest) = harvest_event(level, Some(ctx.player), hand, pos, harvest) else {
        return Interaction::Pass;
    };
    for stack in harvest {
        super::drops::pop_resource(level, pos, stack);
    }
    let pitch = 0.8 + level.random().next_float() * 0.4;
    level.play_block_sound(
        None,
        pos,
        sound_id("block.sweet_berry_bush.pick_berries"),
        SOUND_BLOCKS,
        1.0,
        pitch,
    );
    let new_state = state.set(AGE, 1);
    level.set_block(pos, new_state, update::CLIENTS);
    level.game_event_block(
        events().block_change,
        pos,
        GameEventContext {
            source: Some(ctx.player),
            affected: Some(new_state),
            owner: None,
        },
    );
    Interaction::Success
}

/// `DragonEggBlock.teleport`: the egg jumps to a free spot nearby.
fn dragon_egg_teleport(level: &mut Level, state: BlockState, pos: BlockPos) {
    for _ in 0..1000 {
        let random = level.random();
        let dx = random.next_int_bounded(16) - random.next_int_bounded(16);
        let dy = random.next_int_bounded(8) - random.next_int_bounded(8);
        let dz = random.next_int_bounded(16) - random.next_int_bounded(16);
        let test = BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz);
        if level.block(test).is_air()
            && !level
                .block(BlockPos::new(test.x, test.y - 1, test.z))
                .is_air()
            && level
                .border
                .is_within_bounds(f64::from(test.x), f64::from(test.z))
            && level.in_height(test.y)
        {
            // `BlockUtil.packDifferenceInPosition(pos, testPos, 16, 8, 16)`.
            let packed = ((dx + 16) & 0xFF) << 16 | ((dy + 8) & 0xFF) << 8 | ((dz + 16) & 0xFF);
            level.level_event(None, 2015, pos, packed);
            level.set_block(test, state, update::CLIENTS);
            level.remove_block(pos, false);
            return;
        }
    }
}

/// `LightBlock.useWithoutItem`: operators in creative cycle the light level.
fn light_use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
) -> Interaction {
    if !ctx.game_master {
        return Interaction::Consume;
    }
    let next = (state.get(LEVEL).unwrap_or(0) + 1) % 16;
    level.set_block(pos, state.set(LEVEL, next), update::CLIENTS);
    Interaction::SuccessServer
}

/// `CopperGolemStatueBlock.useItemOn`: anything but an axe turns the statue's pose. On an
/// unwaxed statue (`WeatheringCopperGolemStatueBlock`) honeycomb waxes it instead and an axe
/// brings an unaffected statue back to life.
fn statue_use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    let is_axe = level
        .game_data()
        .is_some_and(|d| d.tags.item(stack.item, hybrid_data::tags::item::AXES));
    let weathering = state.block().info().kind == BlockKind::WeatheringCopperGolemStatueBlock;
    if weathering && !is_axe && item::item_id(stack) == items::HONEYCOMB {
        return ItemInteraction::Pass;
    }
    if is_axe {
        if weathering && state.is(ids::COPPER_GOLEM_STATUE) {
            revive_statue(level, state, pos);
            super::hurt_used_item(level, stack, 1, ctx.player, ctx.hand_slot(), ctx.infinite);
            level.remove_block(pos, false);
            return ItemInteraction::Done(Interaction::Success);
        }
        return ItemInteraction::Pass;
    }
    level.play_block_sound(
        None,
        pos,
        sound_id("entity.copper_golem_become_statue"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    // `Pose.getNextPose`: standing, sitting, running, star, then standing again.
    let pose = state.index_of(COPPER_GOLEM_POSE).unwrap_or(0);
    let next = state
        .with_index(COPPER_GOLEM_POSE, (pose + 1) % 4)
        .unwrap_or(state);
    level.set_block_and_update(pos, next);
    level.game_event_at(Some(ctx.player), events().block_change, pos);
    ItemInteraction::Done(Interaction::Success)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::hooks::{GameHooks, HookWorld};

    struct PotHooks {
        allow: AtomicBool,
        calls: Mutex<Vec<(u128, BlockPos, String, bool)>>,
    }

    impl GameHooks for PotHooks {
        fn flower_pot_manipulate(
            &self,
            _world: HookWorld<'_>,
            player: u128,
            pos: BlockPos,
            item: &ItemStack,
            placing: bool,
        ) -> bool {
            self.calls.lock().unwrap().push((
                player,
                pos,
                crate::hooks::item_snbt(item),
                placing,
            ));
            self.allow.load(Ordering::Relaxed)
        }
    }

    #[test]
    fn flower_pot_manipulate_places_takes_and_honors_cancel() {
        let mut level = crate::level::tests::flat_level();
        let hooks = Arc::new(PotHooks {
            allow: AtomicBool::new(false),
            calls: Mutex::new(Vec::new()),
        });
        level.set_hooks(hooks.clone());
        let network_ids = Arc::clone(level.network_ids_arc());
        let uuid = 0xBEEF_u128;
        let player = level.entities.spawn_player(
            &network_ids,
            uuid,
            Vec3::new(0.0, -60.0, 0.0),
            hybrid_world::entity::Rotation::default(),
            crate::player::PlayerData::placeholder(),
        );
        let pos = BlockPos::new(2, -60, 2);
        assert!(level.set_block(pos, ids::FLOWER_POT.default_state(), update::ALL));
        let ctx = UseContext {
            player,
            may_build: true,
            yaw: 0.0,
            face: Direction::Up,
            hit: Vec3::new(2.5, -59.6, 2.5),
            infinite: false,
            can_eat: false,
            game_master: false,
            main_hand: true,
            off_hand_item: u16::MAX,
            respawn_here: None,
        };
        let dandelion = hybrid_data::registry::ITEM
            .id("minecraft:dandelion")
            .expect("dandelion item");
        let potted = BlockId::by_name("minecraft:potted_dandelion").expect("potted_dandelion");
        let mut stack = ItemStack::new(dandelion, 1);

        // Cancelled place leaves pot empty and keeps stack intact.
        let block = level.block(pos);
        assert_eq!(
            flower_pot_use_item_on(&mut level, block, pos, &ctx, &mut stack),
            ItemInteraction::Done(Interaction::Consume)
        );
        assert_eq!(level.block(pos), ids::FLOWER_POT.default_state());
        assert_eq!(stack.count, 1);

        // Allowed place pots the dandelion and consumes the item.
        hooks.allow.store(true, Ordering::Relaxed);
        let block = level.block(pos);
        assert_eq!(
            flower_pot_use_item_on(&mut level, block, pos, &ctx, &mut stack),
            ItemInteraction::Done(Interaction::Success)
        );
        assert_eq!(level.block(pos), potted.default_state());
        assert_eq!(stack.count, 0);

        // Cancelled take keeps the potted dandelion.
        hooks.allow.store(false, Ordering::Relaxed);
        let block = level.block(pos);
        assert_eq!(
            flower_pot_use_without_item(&mut level, block, pos, &ctx),
            Interaction::Consume
        );
        assert_eq!(level.block(pos), potted.default_state());

        // Allowed take clears the pot back to empty.
        hooks.allow.store(true, Ordering::Relaxed);
        let block = level.block(pos);
        assert_eq!(
            flower_pot_use_without_item(&mut level, block, pos, &ctx),
            Interaction::Success
        );
        assert_eq!(level.block(pos), ids::FLOWER_POT.default_state());

        let calls = hooks.calls.lock().unwrap();
        assert_eq!(calls.len(), 4);
        assert_eq!((calls[0].0, calls[0].1, calls[0].3), (uuid, pos, true));
        assert!(calls[0].2.contains("dandelion"));
        assert_eq!((calls[2].0, calls[2].1, calls[2].3), (uuid, pos, false));
        assert!(calls[2].2.contains("dandelion"));
    }
}
