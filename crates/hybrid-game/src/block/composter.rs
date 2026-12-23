//! Composters (`ComposterBlock`): players and hoppers put compostable items in, a full
//! composter gives bone meal. How many layers an item adds is the `minecraft:context_int_provider`
//! its `minecraft:compostable` component names, evaluated in a `BLOCK_INTERACT` loot context.

use hybrid_data::block::property::LEVEL;

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_world::entity::EntityId;
use serde_json::Value;

use super::{BlockBehaviour, Interaction, ItemInteraction, UseContext, sound_id};
use crate::game_events::events;
use crate::item::{self, ItemStack};
use crate::output::GameEventContext;
use crate::output::SOUND_BLOCKS;
use crate::state::level::Level;
use crate::stats::{Stat, StatType};
pub use hybrid_gamedata::int_provider::{IntProvider, ProviderSite, load_providers};

/// Fills the composter behaviours (its `onPlace` and `tick` are in [`super::redstone`]).
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::COMPOSTER {
        b.use_item_on = Some(use_item_on);
        b.use_without_item = Some(use_without_item);
    }
}

/// The compostable provider of a stack's item, if any.
pub(crate) fn compostable(
    data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
) -> Option<IntProvider> {
    // The stack's own `compostable` (patched or removed): a number or a provider id.
    use hybrid_protocol::components::ids::COMPOSTABLE;
    if stack.is_empty() {
        return None;
    }
    if let Some(p) = stack.patch() {
        if let Some(v) = p.get(COMPOSTABLE) {
            let mut r = hybrid_protocol::codec::Reader::new(v);
            return match crate::recipe::read_resolvable(&mut r, false)? {
                Value::String(id) => data.and_then(|d| d.compostables.get(&id).cloned()),
                n => Some(IntProvider::Constant(
                    n.as_i64().and_then(|n| i32::try_from(n).ok())?,
                )),
            };
        }
        if p.is_removed(COMPOSTABLE) {
            return None;
        }
    }
    let name = item::item_id(stack).info().compostable;
    if name.is_empty() {
        return None;
    }
    data.and_then(|d| d.compostables.get(name).cloned())
}

/// `ComposterBlock.useItemOn`.
fn use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    let fill_level = state.get(LEVEL).unwrap_or(0);
    let Some(provider) = compostable(level.game_data(), stack).filter(|_| fill_level < 8) else {
        return ItemInteraction::TryWithEmptyHand;
    };
    if fill_level < 7 {
        let Some(new_state) = add_layer(level, Some(ctx.player), state, pos, &provider, stack)
        else {
            level.player_effect(ctx.player, super::PlayerEffect::Denied);
            return ItemInteraction::Pass;
        };
        level.level_event(None, 1500, pos, i32::from(new_state != state));
        level.award_stat(ctx.player, Stat::of(StatType::Used, stack.item), 1);
        stack.shrink(1);
    }
    ItemInteraction::Done(Interaction::Success)
}

/// `ComposterBlock.useWithoutItem`: a full composter gives its bone meal.
fn use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
) -> Interaction {
    if state.get(LEVEL) == Some(8) {
        extract_produce(level, Some(ctx.player), state, pos);
        Interaction::Success
    } else {
        Interaction::Pass
    }
}

/// `ComposterBlock.extractProduce`: bone meal pops out, the composter empties.
pub fn extract_produce(
    level: &mut Level,
    source: Option<EntityId>,
    state: BlockState,
    pos: BlockPos,
) -> BlockState {
    // `Vec3.atLowerCornerWithOffset(pos, 0.5, 1.01, 0.5).offsetRandomXZ(random, 0.7F)`.
    let random = level.random();
    let dx = f64::from((random.next_float() - 0.5) * 0.7);
    let dz = f64::from((random.next_float() - 0.5) * 0.7);
    let at = Vec3::new(
        f64::from(pos.x) + 0.5 + dx,
        f64::from(pos.y) + 1.01,
        f64::from(pos.z) + 0.5 + dz,
    );
    let bone_meal = ItemStack::new(hybrid_data::item::ids::BONE_MEAL.0, 1);
    // `setDefaultPickUpDelay`: 10 ticks.
    super::drops::spawn_item_moving(level, at, bone_meal, None, 10, None);
    let empty = empty(level, source, state, pos);
    level.play_block_sound(
        None,
        pos,
        sound_id("block.composter.empty"),
        SOUND_BLOCKS,
        1.0,
        1.0,
    );
    empty
}

/// `ComposterBlock.empty`.
pub fn empty(
    level: &mut Level,
    source: Option<EntityId>,
    state: BlockState,
    pos: BlockPos,
) -> BlockState {
    let new_state = state.set(LEVEL, 0);
    level.set_block_and_update(pos, new_state);
    level.game_event_block(
        events().block_change,
        pos,
        GameEventContext {
            source,
            affected: Some(new_state),
            owner: None,
        },
    );
    new_state
}

/// `ComposterBlock.addLayer` of `stack`; `None` when a plugin cancels it.
pub(super) fn add_layer(
    level: &mut Level,
    source: Option<EntityId>,
    state: BlockState,
    pos: BlockPos,
    provider: &IntProvider,
    stack: &ItemStack,
) -> Option<BlockState> {
    let mut random = level.lend_random();
    let layers = provider_at(provider, level, pos, source, state, &mut random);
    level.restore_random(random);
    let layers = crate::hook_events::compost(level, &level.entities, source, pos, stack, layers)?;
    if layers <= 0 {
        return Some(state);
    }
    let new_level = state
        .get(LEVEL)
        .unwrap_or(0)
        .saturating_add(layers)
        .clamp(0, 7);
    let new_state = state.set(LEVEL, new_level);
    if source.is_some_and(|s| !crate::hook_events::change_block_in(level, s, pos, new_state)) {
        return None;
    }
    level.set_block_and_update(pos, new_state);
    level.game_event_block(
        events().block_change,
        pos,
        GameEventContext {
            source,
            affected: Some(new_state),
            owner: None,
        },
    );
    if new_level == 7 {
        level.schedule_block_tick(pos, state.block(), 20);
    }
    Some(new_state)
}

/// A hopper puts `stack` into a composter below level 7 (`InputContainer.setItem` →
/// `setChanged`): the item becomes a layer at once, unless a plugin cancels it: then it stays
/// out.
pub(super) fn hopper_insert(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    stack: &ItemStack,
) {
    let Some(provider) = compostable(level.game_data(), stack) else {
        return;
    };
    let Some(new_state) = add_layer(level, None, state, pos, &provider, stack) else {
        return;
    };
    level.level_event(None, 1500, pos, i32::from(new_state != state));
}

/// [`IntProvider::get`] at the block `pos` of `level`, read by the interacting entity `source`.
pub fn provider_at<R: RandomSource>(
    provider: &IntProvider,
    level: &Level,
    pos: BlockPos,
    source: Option<EntityId>,
    state: BlockState,
    random: &mut R,
) -> i32 {
    let world = crate::loot::LevelLootWorld::of(level, &level.entities, source);
    let site = ProviderSite {
        world: world.as_ref().map(crate::loot::LevelLootWorld::as_dyn),
        origin: crate::game_events::center(pos),
        source,
    };
    provider.get(level.game_data(), Some(&site), state, random)
}

#[cfg(test)]
mod provider_tests {
    use super::*;

    /// Ids use `/` on every platform, and only the providers of compostable items are loaded.
    #[test]
    fn nested_provider_ids() {
        let root = std::env::temp_dir().join(format!("hybrid-compost-{}", std::process::id()));
        let dir = root.join("data/minecraft/context_int_provider");
        for (file, json) in [
            ("compostable/low.json", "1"),
            ("cooking/other.json", r#"{"type": "minecraft:div"}"#),
        ] {
            let path = dir.join(file);
            hybrid_platform::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
            hybrid_platform::fs::write(path, json).expect("write");
        }
        let providers = load_providers(std::slice::from_ref(&root));
        let _ = hybrid_platform::fs::remove_dir_all(&root);
        assert_eq!(
            providers,
            [
                (
                    "minecraft:compostable/low".to_owned(),
                    IntProvider::Constant(1)
                ),
                (
                    "minecraft:cooking/other".to_owned(),
                    IntProvider::Full("minecraft:cooking/other".into())
                )
            ]
            .into()
        );
    }
}
