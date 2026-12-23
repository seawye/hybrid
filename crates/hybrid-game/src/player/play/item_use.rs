//! Items players use on blocks (`Item.useOn`) and in the air (`Item.use`): the block
//! transformers of axes, shovels and hoes, bone meal, honeycomb, shears on growing plants, fire
//! charges, water bottles on dirt, the debug stick, buckets, glass bottles, lily pads and
//! frogspawn, and right-click equipping (`Equippable.swapWithEquipmentSlot`). Adventure mode
//! `can_place_on` / `can_break` predicates are evaluated here too.

use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::property::{AGE, CHEST_TYPE, FACING, LIT};
use hybrid_data::block::values::ChestType;
use hybrid_data::block::{BlockId, BlockKind, BlockState, ids as blocks};
use hybrid_data::item::ids as items;
use hybrid_data::names;
use hybrid_protocol::components::ids;
use hybrid_protocol::packets::play::serverbound::Hand;

use super::{PlayContext, hurt_and_break};

mod buckets;

use crate::advancements::trigger::{Event, TriggerKind};
use crate::block::sound_id;
use crate::inventory::Drop;
use crate::item::{self, EquipmentSlot, ItemStack};
use crate::level::game_event::{GameEventContext, events};
use crate::level::{Level, SOUND_BLOCKS, SOUND_NEUTRAL, update};
use crate::stats::{Stat, StatType};
pub(crate) use buckets::{mob_bucket_kind, mob_bucket_sound, release_mob};

mod adventure;
mod ray;
use crate::enchant::world::StateProviderExt as _;
pub use adventure::*;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use ray::*;

/// `InteractionResult` of an item use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Used {
    /// `PASS`: the item has no use here.
    Pass,
    /// `FAIL`.
    Fail,
    /// `FAIL` because a plugin cancelled the use the client already predicted.
    Cancelled,
    /// `SUCCESS` (or `CONSUME`): the use happened.
    Success,
    /// `SUCCESS_SERVER`: the use happened; the player sees its own swing.
    SuccessServer,
}

/// A click on a block (`UseOnContext`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Click {
    pub hand: Hand,
    pub pos: BlockPos,
    pub face: Direction,
}

/// The stack in `hand`.
pub(super) fn held(ctx: &PlayContext<'_>, hand: Hand) -> ItemStack {
    match hand {
        Hand::MainHand => ctx.inventory.selected_item().clone(),
        Hand::OffHand => ctx.inventory.offhand.clone(),
    }
}

/// `player.setItemInHand(hand, stack)`.
pub(super) fn set_held(ctx: &mut PlayContext<'_>, hand: Hand, stack: ItemStack) {
    let slot = match hand {
        Hand::MainHand => ctx.inventory.selected_item_mut(),
        Hand::OffHand => Some(&mut ctx.inventory.offhand),
    };
    if let Some(slot) = slot {
        *slot = stack;
    }
}

/// `itemStack.consume(1, player)` of the held stack: creative players keep it.
fn consume_held(ctx: &mut PlayContext<'_>, hand: Hand) {
    if ctx.actor.creative() {
        return;
    }
    let mut stack = held(ctx, hand);
    stack.shrink(1);
    set_held(ctx, hand, stack);
}

/// `ItemUtils.createFilledResult(itemStack, player, filled)`: one of the held stack turns into
/// `filled` (creative players get `filled` once, unless they have it).
fn filled_result(ctx: &mut PlayContext<'_>, hand: Hand, mut filled: ItemStack) {
    if ctx.actor.creative() {
        if !ctx.inventory.contains(&filled) {
            ctx.inventory.add(None, &mut filled, true);
        }
        return;
    }
    let mut stack = held(ctx, hand);
    stack.shrink(1);
    if stack.is_empty() {
        set_held(ctx, hand, filled);
        return;
    }
    set_held(ctx, hand, stack);
    if !ctx.inventory.add(None, &mut filled, false) {
        ctx.drops.push(Drop {
            stack: filled,
            thrown: false,
        });
    }
}

fn used_stat(ctx: &mut PlayContext<'_>, item: u16) {
    ctx.award_stat(Stat::of(StatType::Used, item), 1);
}

// --- useOn -----------------------------------------------------------------------------------

/// `ItemStack.useOn` of the items with a use of their own on blocks (`None` for the others,
/// block items included). The `ITEM_USED` statistic of a successful item interaction is
/// awarded here; the caller fires `item_used_on_block` and `any_block_use`.
pub(super) fn use_on(
    ctx: &mut PlayContext<'_>,
    click: Click,
    sink: &dyn super::PacketSink,
) -> Option<Used> {
    let stack = held(ctx, click.hand);
    let id = item::item_id(&stack);
    let kind = if id == items::BONE_MEAL {
        UseOn::BoneMeal
    } else if id == items::HONEYCOMB {
        UseOn::Honeycomb
    } else if id == items::SHEARS {
        UseOn::Shears
    } else if id == items::FIRE_CHARGE {
        UseOn::FireCharge
    } else if id == items::POTION {
        UseOn::Potion
    } else if id == items::DEBUG_STICK {
        UseOn::DebugStick
    } else if !own_use_on(id)
        && let Some(transformer) = item::block_transformer(&stack)
    {
        // `Item.useOn`: only items without a `useOn` of their own read the component.
        UseOn::Transform(transformer)
    } else {
        return None;
    };
    if ctx.actor.game_mode == hybrid_config::GameMode::Adventure
        && !can_place_on(ctx, &stack, click.pos)
    {
        return Some(Used::Pass);
    }
    ctx.level.level_mut()?;
    let creative = ctx.actor.creative();
    let count = stack.count;
    let result = match kind {
        UseOn::Transform(name) => transform(ctx, click, name),
        UseOn::BoneMeal => bone_meal(ctx, click),
        UseOn::Honeycomb => honeycomb(ctx, click),
        UseOn::Shears => shears(ctx, click),
        UseOn::FireCharge => fire_charge(ctx, click),
        UseOn::Potion => water_bottle_on_mud(ctx, click),
        UseOn::DebugStick => debug_stick(ctx, click.pos, true, click.hand, sink),
    };
    if creative {
        // `ServerPlayerGameMode.useItemOn`: creative players keep the count.
        let mut now = held(ctx, click.hand);
        if now.item == stack.item && !now.is_empty() {
            now.count = count;
            set_held(ctx, click.hand, now);
        } else if now.is_empty() {
            set_held(ctx, click.hand, stack.clone());
        }
    }
    if matches!(result, Used::Success | Used::SuccessServer) {
        used_stat(ctx, stack.item);
    }
    Some(result)
}

/// Whether the item's class overrides `Item.useOn` (block items, spawn eggs, minecarts, maps,
/// hanging entities, leads, ...), so a `block_transformer` component does nothing on it. The
/// classes handled before [`use_on`] (compass, flint and steel, ender eye, end crystal, brush)
/// and the ones it handles itself are left out.
fn own_use_on(id: hybrid_data::item::ItemId) -> bool {
    if id.block().is_some() {
        return true;
    }
    let name = id.name().strip_prefix("minecraft:").unwrap_or(id.name());
    name.ends_with("_spawn_egg")
        || name.ends_with("minecart")
        || name.ends_with("_cushion")
        || (name.ends_with("_map") && name != "map")
        || matches!(
            name,
            "lead"
                | "painting"
                | "item_frame"
                | "glow_item_frame"
                | "armor_stand"
                | "firework_rocket"
                | "splash_potion"
                | "lingering_potion"
        )
}

#[derive(Clone, Copy)]
enum UseOn {
    Transform(item::TransformerRef),
    BoneMeal,
    Honeycomb,
    Shears,
    FireCharge,
    Potion,
    DebugStick,
}

/// The first transform of the `name` transformer (`minecraft:block_transformer`) whose faces
/// allow `face` and whose provider gives a state at `pos` (`getOptionalState` with the level
/// random).
fn find_transform(
    level: &mut Level,
    transformer: item::TransformerRef,
    pos: BlockPos,
    face: Direction,
) -> Option<(crate::block::transformer::TransformData, BlockState)> {
    let level_data = level.game_data_arc().cloned();
    let d = level_data.as_deref()?;
    let list = match transformer {
        item::TransformerRef::Id(id) => d.block_transformers.by_id(id)?,
        item::TransformerRef::Name(name) => d.block_transformers.get(name)?,
    };
    for t in list {
        if t.disallowed_faces.contains(&face) {
            continue;
        }
        let mut random = level.random_ref().clone();
        let state = t.provider.get_optional_state(level, &mut random, pos);
        *level.random() = random;
        if let Some(state) = state {
            return Some((t.clone(), state));
        }
    }
    None
}

/// `instanceof CopperChestBlock` (the waxable and scrapable chests).
fn is_copper_chest(state: BlockState) -> bool {
    matches!(
        state.block().info().kind,
        BlockKind::CopperChestBlock | BlockKind::WeatheringCopperChestBlock
    )
}

/// `ChestBlock.getConnectedBlockPos`.
fn connected_chest_pos(pos: BlockPos, state: BlockState) -> BlockPos {
    use hybrid_block::clockwise;
    let facing = state.get(FACING).unwrap_or(Direction::North);
    let side = if state.get(CHEST_TYPE) == Some(ChestType::Left) {
        clockwise(facing)
    } else {
        clockwise(facing).opposite()
    };
    pos.relative(side)
}

/// `BlockTransformer.transformBlock`.
fn transform(ctx: &mut PlayContext<'_>, click: Click, transformer: item::TransformerRef) -> Used {
    // `playerHasBlockingItemUseIntent`: a shield in the off hand is raised instead.
    let offhand = &ctx.inventory.offhand;
    let shield = crate::blocking::has_blocks_attacks(offhand);
    if click.hand == Hand::MainHand && shield && !ctx.actor.sneaking {
        return Used::Pass;
    }
    let player = ctx.actor.entity;
    let stack = held(ctx, click.hand);
    let pos = click.pos;
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let Some((t, target)) = find_transform(level, transformer, pos, click.face) else {
        return Used::Pass;
    };
    let updated = if t.update_from_neighbors {
        update_from_neighbour_shapes(level, target, pos)
    } else {
        target
    };
    if !may_change(ctx, pos, updated) {
        return Used::Cancelled;
    }
    ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
        Event::ItemUsedOnBlock(pos, state, stack.clone())
    });
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let old = level.block(pos);
    if let Some(table) = &t.loot {
        let drops = crate::block::interact::interact_loot(level, table, old);
        for drop in drops {
            if t.drop_from_face {
                pop_resource_from_face(level, pos, click.face, drop);
            } else {
                crate::block::drops::pop_resource(level, pos, drop);
            }
        }
    }
    // Tools are not stackable: they lose durability.
    if item::is_stackable(&stack) {
        if t.consume_on_use {
            consume_held(ctx, click.hand);
        }
    } else {
        hurt_and_break(ctx, click.hand, t.item_damage_per_use);
    }
    lend_change(ctx, pos, updated, player);
    let Some(level) = ctx.level.level_mut() else {
        return Used::Success;
    };
    level.play_block_sound(player, pos, sound_id(&t.sound), SOUND_BLOCKS, 1.0, 1.0);
    if t.particle != 0 {
        level.level_event(player, t.particle, pos, 0);
    }
    if t.copper_chest
        && is_copper_chest(old)
        && old.get(CHEST_TYPE).is_some_and(|v| v != ChestType::Single)
    {
        let other = connected_chest_pos(pos, old);
        let other_state = level.block(other);
        level.game_event_block(
            events().block_change,
            other,
            GameEventContext::with_state(player, other_state),
        );
        if t.particle != 0 {
            level.level_event(player, t.particle, other, 0);
        }
    }
    Used::Success
}

/// `Block.updateFromNeighbourShapes`.
fn update_from_neighbour_shapes(level: &mut Level, state: BlockState, pos: BlockPos) -> BlockState {
    let mut out = state;
    for direction in crate::block::place::util::UPDATE_SHAPE_ORDER {
        let neighbour = pos.relative(direction);
        let neighbour_state = level.block(neighbour);
        out = level.update_shape(out, pos, direction, neighbour, neighbour_state);
    }
    out
}

/// `Block.popResourceFromFace`.
fn pop_resource_from_face(level: &mut Level, pos: BlockPos, face: Direction, stack: ItemStack) {
    use crate::block::place::util::DirExt;
    use hybrid_base::random::RandomSource;
    let (sx, sy, sz) = (face.step_x(), face.step_y(), face.step_z());
    let half = 0.125;
    let mut between = |a: f64, b: f64| a + level.random().next_double() * (b - a);
    let x = f64::from(pos.x)
        + 0.5
        + if sx == 0 {
            between(-0.25, 0.25)
        } else {
            f64::from(sx) * (0.5 + half)
        };
    let y = f64::from(pos.y)
        + 0.5
        + if sy == 0 {
            between(-0.25, 0.25)
        } else {
            f64::from(sy) * (0.5 + half)
        }
        - half;
    let z = f64::from(pos.z)
        + 0.5
        + if sz == 0 {
            between(-0.25, 0.25)
        } else {
            f64::from(sz) * (0.5 + half)
        };
    let dx = if sx == 0 {
        between(-0.1, 0.1)
    } else {
        f64::from(sx) * 0.1
    };
    let dy = if sy == 0 {
        between(0.0, 0.1)
    } else {
        f64::from(sy) * 0.1 + 0.1
    };
    let dz = if sz == 0 {
        between(-0.1, 0.1)
    } else {
        f64::from(sz) * 0.1
    };
    // `popResource`: the position and motion are drawn before the stack and the rule are seen.
    if stack.is_empty() || !level.settings.block_drops {
        return;
    }
    crate::block::drops::spawn_item_with_motion(
        level,
        Vec3::new(x, y, z),
        stack,
        Vec3::new(dx, dy, dz),
        10,
    );
}

/// Sets the block an item changed and tells the world, the player in it for the plugins.
/// Bukkit's `EntityChangeBlockEvent` of the player: whether plugins let its item turn the block
/// at `pos` into `state`.
pub(super) fn may_change(ctx: &mut PlayContext<'_>, pos: BlockPos, state: BlockState) -> bool {
    let Some(player) = ctx.actor.entity else {
        return true;
    };
    if !crate::hook_events::wants_change_block(ctx.hooks) {
        return true;
    }
    ctx.lend_level(|level| {
        level
            .level_mut()
            .is_none_or(|level| crate::hook_events::change_block_in(level, player, pos, state))
    })
}

fn lend_change(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    state: BlockState,
    player: Option<hybrid_world::entity::EntityId>,
) {
    ctx.lend_level(|level| {
        if let Some(level) = level.level_mut() {
            level.set_block(pos, state, update::ALL_IMMEDIATE);
            level.game_event_block(
                events().block_change,
                pos,
                GameEventContext::with_state(player, state),
            );
        }
    });
}

/// `BoneMealItem.useOn`.
fn bone_meal(ctx: &mut PlayContext<'_>, click: Click) -> Used {
    let player = ctx.actor.entity;
    let at = ctx.actor.pos;
    let mut stack = held(ctx, click.hand);
    let uuid = ctx.actor.uuid;
    let used = ctx.lend_level(|level| {
        let level = level.level_mut()?;
        let pos = click.pos;
        let relative = pos.relative(click.face);
        let mut result = Used::Success;
        let grown = if crate::block::bonemeal::fertilize(level, pos, &mut stack, uuid) {
            // `growCrop` on the server: `SUCCESS_SERVER`.
            result = Used::SuccessServer;
            Some(pos)
        } else if crate::block_types::is_face_sturdy(level.block(pos), click.face)
            && crate::block::bonemeal::grow_water_plant_from(
                level,
                relative,
                Some(click.face),
                &mut stack,
            )
        {
            Some(relative)
        } else {
            None
        };
        let at_pos = grown?;
        // `causeUseVibration`: the stack's `use_effects` (an emptied stack has none).
        if !stack.is_empty() && hybrid_item::consumable::use_vibrations(&stack) {
            level.game_event(
                events().item_interact_finish,
                at,
                GameEventContext::of(player),
            );
        }
        level.level_event(None, 1505, at_pos, 15);
        Some(result)
    });
    let Some(result) = used else {
        return Used::Pass;
    };
    set_held(ctx, click.hand, stack);
    result
}

/// `HoneycombItem.useOn`: waxes a copper block.
fn honeycomb(ctx: &mut PlayContext<'_>, click: Click) -> Used {
    let player = ctx.actor.entity;
    let pos = click.pos;
    let stack = held(ctx, click.hand);
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let old = level.block(pos);
    let Some(waxed) = crate::block::dispenser::waxed(old) else {
        return Used::Pass;
    };
    if !may_change(ctx, pos, waxed) {
        return Used::Cancelled;
    }
    ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
        Event::ItemUsedOnBlock(pos, state, stack)
    });
    let mut stack = held(ctx, click.hand);
    stack.shrink(1);
    set_held(ctx, click.hand, stack);
    lend_change(ctx, pos, waxed, player);
    let Some(level) = ctx.level.level_mut() else {
        return Used::Success;
    };
    level.level_event(player, 3003, pos, 0);
    let sound = sound_id("item.honeycomb.wax_on");
    level.play_block_sound(player, pos, sound, SOUND_BLOCKS, 1.0, 1.0);
    if is_copper_chest(old) && old.get(CHEST_TYPE).is_some_and(|v| v != ChestType::Single) {
        let other = connected_chest_pos(pos, old);
        let other_state = level.block(other);
        level.game_event_block(
            events().block_change,
            other,
            GameEventContext::with_state(player, other_state),
        );
        level.level_event(player, 3003, other, 0);
        level.play_block_sound(player, pos, sound, SOUND_BLOCKS, 1.0, 1.0);
    }
    Used::Success
}

/// `ShearsItem.useOn`: a growing plant (kelp, vines, …) stops growing.
fn shears(ctx: &mut PlayContext<'_>, click: Click) -> Used {
    let player = ctx.actor.entity;
    let pos = click.pos;
    let stack = held(ctx, click.hand);
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let state = level.block(pos);
    // `GrowingPlantHeadBlock` that is not at its maximum age.
    let head = matches!(
        state.block().info().kind,
        BlockKind::KelpBlock
            | BlockKind::WeepingVinesBlock
            | BlockKind::TwistingVinesBlock
            | BlockKind::CaveVinesBlock
    );
    if !head || state.get(AGE).is_none_or(|age| age >= 25) {
        return Used::Pass;
    }
    let max_age = state.set(AGE, 25);
    ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
        Event::ItemUsedOnBlock(pos, state, stack)
    });
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let sound = sound_id("block.growing_plant.crop");
    level.play_block_sound(player, pos, sound, SOUND_BLOCKS, 1.0, 1.0);
    lend_change(ctx, pos, max_age, player);
    hurt_and_break(ctx, click.hand, 1);
    Used::Success
}

/// `FireChargeItem.useOn`: lights a campfire or candle, or places fire on the clicked face.
fn fire_charge(ctx: &mut PlayContext<'_>, click: Click) -> Used {
    let player = ctx.actor.entity;
    let uuid = ctx.actor.uuid;
    let forward = crate::block::place::horizontal_direction_of(ctx.actor.y_rot);
    let lightable = super::can_light(ctx.level.block(click.pos));
    let data = ctx.data;
    let used = ctx.lend_level(|level| {
        let level = level.level_mut()?;
        // Bukkit's `BlockIgniteEvent` (`FIREBALL`): a cancelled use does nothing.
        let target = if lightable {
            click.pos
        } else {
            click.pos.relative(click.face)
        };
        if !crate::block::hook_events::may_ignite(
            level,
            target,
            crate::hooks::codes::ignite_cause::FIREBALL,
            uuid,
            uuid,
        ) {
            return Some(false);
        }
        Some(if lightable {
            let state = level.block(click.pos);
            play_fire_charge_sound(level, click.pos);
            level.set_block_and_update(click.pos, state.set(LIT, true));
            level.game_event_at(player, events().block_change, click.pos);
            true
        } else {
            let target = click.pos.relative(click.face);
            let fire = crate::block::place::base_fire_state(Some(data), level, target);
            let placeable = level.block(target).is_air()
                && (level.can_survive(fire, target)
                    || crate::block::portal::lights_portal(level, target, forward));
            if placeable {
                play_fire_charge_sound(level, target);
                level.set_block_and_update(target, fire);
                level.game_event_at(player, events().block_place, target);
            }
            placeable
        })
    });
    match used {
        None => return Used::Pass,
        Some(false) => return Used::Fail,
        Some(true) => {}
    }
    let mut stack = held(ctx, click.hand);
    stack.shrink(1);
    set_held(ctx, click.hand, stack);
    Used::Success
}

/// `FireChargeItem.playSound`.
pub(crate) fn play_fire_charge_sound(level: &mut Level, pos: BlockPos) {
    use hybrid_base::random::RandomSource;
    let a = level.random().next_float();
    let b = level.random().next_float();
    let pitch = (a - b) * 0.2 + 1.0;
    let sound = sound_id("item.firecharge.use");
    level.play_block_sound(None, pos, sound, SOUND_BLOCKS, 1.0, pitch);
}

/// `PotionItem.useOn`: a water bottle turns dirt into mud.
fn water_bottle_on_mud(ctx: &mut PlayContext<'_>, click: Click) -> Used {
    let stack = held(ctx, click.hand);
    let water = hybrid_data::registry::POTION.id(names::potion::WATER);
    if click.face == Direction::Down || water.is_none() || crate::recipe::potion_of(&stack) != water
    {
        return Used::Pass;
    }
    let pos = click.pos;
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    if !crate::block::block_tags()
        .convertible_to_mud
        .contains(level.block(pos))
    {
        return Used::Pass;
    }
    if !may_change(ctx, pos, blocks::MUD.default_state()) {
        return Used::Cancelled;
    }
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let splash = sound_id("entity.generic.splash");
    level.play_block_sound(None, pos, splash, SOUND_BLOCKS, 1.0, 1.0);
    filled_result(ctx, click.hand, ItemStack::new(items::GLASS_BOTTLE.0, 1));
    let Some(level) = ctx.level.level_mut() else {
        return Used::Success;
    };
    // `sendParticles(SPLASH, x + nextDouble, y + 1, z + nextDouble, 1, 0, 0, 0, 1)` five
    // times.
    for _ in 0..5 {
        use hybrid_base::random::RandomSource;
        let x = f64::from(pos.x) + level.random().next_double();
        let z = f64::from(pos.z) + level.random().next_double();
        level.send_particles(
            crate::level::particles::simple(names::particle_type::SPLASH),
            Vec3::new(x, f64::from(pos.y) + 1.0, z),
            1,
            Vec3::ZERO,
            1.0,
        );
    }
    let empty = sound_id("item.bottle.empty");
    level.play_block_sound(None, pos, empty, SOUND_BLOCKS, 1.0, 1.0);
    level.game_event_at(None, events().fluid_place, pos);
    level.set_block_and_update(pos, blocks::MUD.default_state());
    Used::Success
}

/// `DebugStickItem.handleInteraction`: `cycle` changes the selected property of the block
/// (`useOn`), else the next property is selected (`canDestroyBlock`). Only creative operators
/// can use it.
pub(super) fn debug_stick(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    cycle: bool,
    hand: Hand,
    sink: &dyn super::PacketSink,
) -> Used {
    use hybrid_protocol::packets::play::clientbound::SystemChat;
    use hybrid_protocol::text::Component;
    if !(ctx.actor.creative() && ctx.actor.permission_level >= 2) {
        return Used::Fail;
    }
    let state = ctx.level.block(pos);
    let block = state.block();
    let properties = block.info().properties;
    let message = |_: &mut PlayContext<'_>, key: &str, args: Vec<Component>| {
        sink.send(&SystemChat {
            content: Component::translatable(key, args),
            overlay: true,
        });
    };
    if properties.is_empty() {
        message(
            ctx,
            "item.minecraft.debug_stick.empty",
            vec![Component::text(block.name())],
        );
        return Used::Fail;
    }
    let infos: Vec<&'static hybrid_data::block::PropertyInfo> = properties
        .iter()
        .filter_map(|&p| hybrid_data::block::PROPERTIES.get(usize::from(p)))
        .collect();
    let mut stack = held(ctx, hand);
    let Some(mut selected) = debug_stick_state(&stack) else {
        return Used::Fail;
    };
    let current = selected
        .iter()
        .find(|(b, _)| *b == block.name())
        .and_then(|(_, p)| infos.iter().position(|i| i.name == p));
    let backward = ctx.actor.sneaking;
    let relative = |len: usize, at: Option<usize>| -> usize {
        match at {
            // `Util.findPreviousInIterable` without a current value ends on the last one.
            None if backward => len.saturating_sub(1),
            None => 0,
            Some(i) if backward => i.checked_sub(1).unwrap_or(len.saturating_sub(1)),
            Some(i) => i.saturating_add(1).checked_rem(len).unwrap_or(0),
        }
    };
    if cycle {
        let Some(&property) = infos.get(current.unwrap_or(0)) else {
            return Used::Fail;
        };
        let value_at = property
            .values
            .iter()
            .position(|v| state.value_by_name(property.name) == Some(*v));
        let Some(&next) = property
            .values
            .get(relative(property.values.len(), value_at))
        else {
            return Used::Fail;
        };
        let new_state = state.with_by_name(property.name, next).unwrap_or(state);
        ctx.level
            .set_block(pos, new_state, update::CLIENTS | update::KNOWN_SHAPE);
        message(
            ctx,
            "item.minecraft.debug_stick.update",
            vec![Component::text(property.name), Component::text(next)],
        );
    } else {
        let Some(&property) = infos.get(relative(infos.len(), current)) else {
            return Used::Fail;
        };
        selected.retain(|(b, _)| *b != block.name());
        selected.push((block.name().to_owned(), property.name.to_owned()));
        stack.set_component(ids::DEBUG_STICK_STATE, encode_debug_stick_state(&selected));
        set_held(ctx, hand, stack);
        let value = state.value_by_name(property.name).unwrap_or_default();
        message(
            ctx,
            "item.minecraft.debug_stick.select",
            vec![Component::text(property.name), Component::text(value)],
        );
    }
    Used::Success
}

/// The `minecraft:debug_stick_state` component: block name to selected property name. It has
/// only a persistent codec, so the wire carries it as one NBT compound
/// (`{"minecraft:<block>": "<property>"}`).
fn debug_stick_state(stack: &ItemStack) -> Option<Vec<(String, String)>> {
    let Some(data) = stack.component(ids::DEBUG_STICK_STATE) else {
        // The debug stick's default component is an empty map.
        return (item::item_id(stack) == items::DEBUG_STICK).then(Vec::new);
    };
    let mut input = data;
    let mut budget = hybrid_nbt::Budget::file();
    let Ok(Some(hybrid_nbt::Tag::Compound(c))) =
        hybrid_nbt::read::read_network(&mut input, &mut budget)
    else {
        return None;
    };
    Some(
        c.iter()
            .filter_map(|(block, property)| match property {
                hybrid_nbt::Tag::String(p) => Some((block.to_owned(), p.clone())),
                _ => None,
            })
            .collect(),
    )
}

fn encode_debug_stick_state(selected: &[(String, String)]) -> Box<[u8]> {
    let mut c = hybrid_nbt::Compound::new();
    for (block, property) in selected {
        if BlockId::by_name(block).is_some() {
            c.insert(block.clone(), hybrid_nbt::Tag::String(property.clone()));
        }
    }
    let mut out = Vec::new();
    let _ = hybrid_nbt::write::write_network_compound(&c, &mut out);
    out.into()
}

// --- Adventure mode --------------------------------------------------------------------------

/// What `Item.use` of a handled item did; `Place` asks the caller to place the held block item
/// at the position above the hit water (`PlaceOnWaterBlockItem.use`).
pub(super) enum UseAir {
    Done(Used),
    PlaceOnWater(BlockPos, Direction, Vec3),
}

/// `Item.use` of buckets, glass bottles, lily pads and frogspawn, and swappable equipment
/// (`None` for items handled elsewhere).
pub(super) fn use_item(
    ctx: &mut PlayContext<'_>,
    hand: Hand,
    y_rot: f32,
    x_rot: f32,
) -> Option<UseAir> {
    let stack = held(ctx, hand);
    if stack.is_empty() {
        return None;
    }
    let id = item::item_id(&stack);
    ctx.level.level_mut()?;
    if let Some(content) = buckets::bucket_content(id) {
        return Some(UseAir::Done(buckets::bucket(
            ctx, hand, y_rot, x_rot, content,
        )));
    }
    if id == items::GLASS_BOTTLE {
        return Some(UseAir::Done(glass_bottle(ctx, hand, y_rot, x_rot)));
    }
    if let Some(ty) = crate::mob::animal::spawn_egg_type(&stack) {
        return Some(UseAir::Done(spawn_egg_in_liquid(
            ctx, hand, y_rot, x_rot, ty,
        )));
    }
    if id == items::LILY_PAD || id == items::FROGSPAWN {
        let (pos, face, hit) = pov_hit(ctx, y_rot, x_rot, true)?;
        return Some(UseAir::PlaceOnWater(pos.relative(Direction::Up), face, hit));
    }
    if item::equippable(&stack).is_some_and(|e| e.swappable)
        && stack.component(ids::CONSUMABLE).is_none()
    {
        return Some(UseAir::Done(swap_with_equipment_slot(ctx, hand)));
    }
    None
}

/// `SpawnEggItem.use`: looking at a water or lava source (`SOURCE_ONLY`), the egg's mob
/// spawns inside it without moving down.
fn spawn_egg_in_liquid(
    ctx: &mut PlayContext<'_>,
    hand: Hand,
    y_rot: f32,
    x_rot: f32,
    ty: hybrid_data::entity::EntityTypeId,
) -> Used {
    let Some((pos, face, _)) = pov_hit(ctx, y_rot, x_rot, true) else {
        return Used::Pass;
    };
    let kind = crate::mob::Kind::of(ty);
    // `EntityType.canSpawn`: no monsters in Peaceful (the egg is kept).
    let peaceful = ctx
        .level
        .level()
        .is_some_and(|l| l.spawner_env.difficulty == crate::rules::Difficulty::Peaceful);
    if peaceful && kind.is_some_and(|k| !k.allowed_in_peaceful()) {
        return Used::Fail;
    }
    let state = ctx.level.block(pos);
    if !state.is(blocks::WATER) && !state.is(blocks::LAVA) {
        return Used::Pass;
    }
    let stack = held(ctx, hand);
    // `level.mayInteract` and `player.mayUseItemAt(pos, face, stack)`.
    let may_build = ctx.actor.game_mode != hybrid_config::GameMode::Adventure
        || can_place_on(ctx, &stack, pos.relative(face.opposite()));
    if !may_interact(ctx, pos) || !may_build {
        return Used::Fail;
    }
    let player = ctx.actor.entity;
    let op = ctx.actor.permission_level > 0;
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let reason = crate::mob::fam::SpawnReason::SpawnItemUse;
    let spawned = match kind {
        Some(kind) => {
            crate::mob::animal::spawn_from_item(level, kind, &stack, pos, reason, false, false)
        }
        None => {
            crate::mob::animal::spawn_entity_from_item(level, ty, &stack, pos, reason, false, op)
        }
    };
    if spawned.is_none() {
        return Used::Fail;
    }
    level.game_event_at(player, events().entity_place, pos);
    if !ctx.actor.creative() {
        let mut left = stack.clone();
        left.shrink(1);
        set_held(ctx, hand, left);
    }
    used_stat(ctx, stack.item);
    Used::Success
}

/// `ServerLevel.mayInteract`: not spawn protected and inside the world border.
fn may_interact(ctx: &PlayContext<'_>, pos: BlockPos) -> bool {
    !(ctx.spawn_protected)(pos) && ctx.level.within_border(pos)
}

/// `BottleItem.use`: dragon's breath from a dragon's cloud around the player, else water.
fn glass_bottle(ctx: &mut PlayContext<'_>, hand: Hand, y_rot: f32, x_rot: f32) -> Used {
    let player = ctx.actor.entity;
    let at = ctx.actor.pos;
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    let own = player
        .and_then(|p| level.entities.store.get(p).map(|e| e.aabb()))
        .unwrap_or_else(|| {
            Aabb::new(
                at.x - 0.3,
                at.y,
                at.z - 0.3,
                at.x + 0.3,
                at.y + 1.8,
                at.z + 0.3,
            )
        });
    let area = Aabb::new(
        own.min_x - 2.0,
        own.min_y - 2.0,
        own.min_z - 2.0,
        own.max_x + 2.0,
        own.max_y + 2.0,
        own.max_z + 2.0,
    );
    let mut clouds = Vec::new();
    level
        .entities
        .store
        .for_each_in(&area, false, |id| clouds.push(id));
    let cloud = clouds.into_iter().find(|&id| {
        crate::effect::cloud::owner(&mut level.entities, id).is_some_and(|o| {
            level
                .entities
                .mob(o)
                .is_some_and(|m| m.kind == crate::mob::Kind::EnderDragon)
        })
    });
    if let Some(cloud) = cloud {
        let radius = level.entities.cloud(cloud).map_or(0.0, |c| c.radius);
        crate::effect::cloud::set_radius(&mut level.entities, cloud, radius - 0.5);
        let sound = sound_id("item.bottle.fill_dragonbreath");
        level.play_sound(None, at.x, at.y, at.z, sound, SOUND_NEUTRAL, 1.0, 1.0);
        ctx.lend_level(|level| {
            if let Some(level) = level.level_mut() {
                level.game_event(events().fluid_pickup, at, GameEventContext::of(player));
            }
        });
        let Some(level) = ctx.level.level_mut() else {
            return Used::Success;
        };
        let target = crate::advancements::view::snapshot(Some(ctx.data), &level.entities, cloud);
        let stack = held(ctx, hand);
        ctx.trigger(Event::EntityItem(
            TriggerKind::PLAYER_INTERACTED_WITH_ENTITY,
            target,
            stack.clone(),
        ));
        used_stat(ctx, stack.item);
        filled_result(ctx, hand, ItemStack::new(items::DRAGON_BREATH.0, 1));
        return Used::Success;
    }
    let Some((pos, _, _)) = pov_hit(ctx, y_rot, x_rot, true) else {
        return Used::Pass;
    };
    if !may_interact(ctx, pos) {
        return Used::Pass;
    }
    let Some(level) = ctx.level.level_mut() else {
        return Used::Pass;
    };
    if !crate::block::fluid::is_water(level.fluid(pos)) {
        return Used::Pass;
    }
    let sound = sound_id("item.bottle.fill");
    level.play_sound(player, at.x, at.y, at.z, sound, SOUND_NEUTRAL, 1.0, 1.0);
    ctx.lend_level(|level| {
        if let Some(level) = level.level_mut() {
            level.game_event_at(player, events().fluid_pickup, pos);
        }
    });
    let stack = held(ctx, hand);
    used_stat(ctx, stack.item);
    filled_result(ctx, hand, crate::block::dispenser::water_potion());
    Used::Success
}

/// `Equippable.swapWithEquipmentSlot`: armour and elytra go on the player, the worn item into
/// the hand.
fn swap_with_equipment_slot(ctx: &mut PlayContext<'_>, hand: Hand) -> Used {
    let in_hand = held(ctx, hand);
    // `canBeEquippedBy(player)`.
    if !item::equippable(&in_hand)
        .is_some_and(|e| e.can_be_equipped_by(Some(ctx.data), hybrid_data::entity::ids::PLAYER.0))
    {
        return Used::Pass;
    }
    let slot = item::equipment_slot(&in_hand);
    let index = match slot {
        EquipmentSlot::Feet => 36,
        EquipmentSlot::Legs => 37,
        EquipmentSlot::Chest => 38,
        EquipmentSlot::Head => 39,
        _ => return Used::Pass,
    };
    let worn = ctx.inventory.get(index).clone();
    let creative = ctx.actor.creative();
    let bound = ctx.data.prevents_armor_change(&worn);
    if (bound && !creative) || in_hand.same_item_same_components(&worn) {
        return Used::Fail;
    }
    used_stat(ctx, in_hand.item);
    let equipped;
    if in_hand.count <= 1 {
        let to_hand = if worn.is_empty() {
            in_hand.clone()
        } else {
            worn.clone()
        };
        equipped = in_hand.clone();
        ctx.inventory.set(index, equipped.clone());
        if creative {
            // `inHand.copy()`: the hand keeps its stack.
            if !worn.is_empty() {
                set_held(ctx, hand, worn.clone());
            }
        } else if worn.is_empty() {
            set_held(ctx, hand, ItemStack::EMPTY);
        } else {
            set_held(ctx, hand, to_hand);
        }
    } else {
        let mut rest = in_hand.clone();
        equipped = rest.split(1);
        if creative {
            rest = in_hand.clone();
        }
        ctx.inventory.set(index, equipped.clone());
        set_held(ctx, hand, rest);
        let mut to_inventory = worn.clone();
        if !to_inventory.is_empty() && !ctx.inventory.add(None, &mut to_inventory, false) {
            ctx.drops.push(Drop {
                stack: to_inventory,
                thrown: false,
            });
        }
    }
    on_equip_item(ctx, slot, &worn, &equipped);
    Used::Success
}

/// `LivingEntity.onEquipItem` of a player's equipment slot ([`crate::equip`]): the equip sound
/// of an item made for the slot, seeded by the player's random, and `equip` or `unequip`.
pub(crate) fn on_equip_item(
    ctx: &mut PlayContext<'_>,
    slot: EquipmentSlot,
    old: &ItemStack,
    new: &ItemStack,
) {
    if ctx.actor.game_mode == hybrid_config::GameMode::Spectator
        || ctx.actor.first_tick
        || old.same_item_same_components(new)
    {
        return;
    }
    let (player, at) = (ctx.actor.entity, ctx.actor.pos);
    let seed = crate::equip::equip_sound(slot, new)
        .and(ctx.survival.as_deref_mut().map(|s| &mut s.random))
        .map(hybrid_base::random::RandomSource::next_long);
    let Some(level) = ctx.level.level_mut() else {
        return;
    };
    crate::equip::player_equip_effects(level, player, at, slot, new, seed);
}

/// `onEquipItem` from `setByPlayer` on armour slots and the offhand slot of `InventoryMenu`.
pub(crate) fn flush_equips(ctx: &mut PlayContext<'_>) {
    if ctx.inventory.equips.is_empty() {
        return;
    }
    for (slot, old, new) in std::mem::take(&mut ctx.inventory.equips) {
        on_equip_item(ctx, slot, &old, &new);
    }
}
