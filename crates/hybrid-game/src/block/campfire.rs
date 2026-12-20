//! Campfires (`CampfireBlock`, `CampfireBlockEntity`): four slots of food that cook while the
//! fire is lit and cool down while it is not; shovels douse the fire.

use crate::hooks::EventKind;
use hybrid_base::BlockPos;
use hybrid_data::block::property::LIT;
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};

use super::{BlockBehaviour, Interaction, ItemInteraction, UseContext};
use crate::game_events::events;
use crate::hooks::HookWorld;
use crate::inventory_events;
use crate::item::ItemStack;
use crate::output::GameEventContext;
use crate::recipe::CookingKind;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;

/// `BURN_COOL_SPEED`.
const BURN_COOL_SPEED: i32 = 2;

pub use crate::state::block::campfire::Campfire;

/// Paper's saved key of [`Campfire::stopped`] (a byte per slot).
pub const STOPPED_KEY: &str = "Paper.StopCooking";

impl Campfire {
    /// `loadAdditional`.
    pub fn load(&mut self, nbt: &Compound) {
        self.items = Default::default();
        super::container::load_items(nbt, &mut self.items);
        read_ints(nbt, "CookingTimes", &mut self.progress);
        read_ints(nbt, "CookingTotalTimes", &mut self.time);
        // Paper's key, kept and saved with the other foreign keys of the block entity.
        self.stopped = [false; 4];
        if let Some(Tag::ByteArray(flags)) = nbt.get(STOPPED_KEY) {
            for (s, f) in self.stopped.iter_mut().zip(flags) {
                *s = *f != 0;
            }
        }
    }

    /// The slots that do not cook as a bit mask (bit `i`: slot `i`).
    pub fn stopped_mask(&self) -> u8 {
        self.stopped
            .iter()
            .enumerate()
            .fold(0, |m, (i, &s)| if s { m | (1 << i) } else { m })
    }

    /// Sets the slots that do not cook from a bit mask; the tag to save under [`STOPPED_KEY`]
    /// (`None` when every slot cooks).
    pub fn set_stopped_mask(&mut self, mask: u8) -> Option<Tag> {
        for (i, s) in self.stopped.iter_mut().enumerate() {
            *s = mask & (1 << i) != 0;
        }
        (mask & 0xF != 0)
            .then(|| Tag::ByteArray(self.stopped.iter().map(|&s| i8::from(s)).collect()))
    }

    /// `saveAdditional`.
    pub fn save(&self, out: &mut Compound) {
        super::container::save_items_always(&self.items, out);
        out.insert("CookingTimes", Tag::IntArray(self.progress.to_vec()));
        out.insert("CookingTotalTimes", Tag::IntArray(self.time.to_vec()));
    }

    /// `getUpdateTag`: the items only.
    pub fn update_tag(&self) -> Compound {
        let mut out = Compound::new();
        super::container::save_items_always(&self.items, &mut out);
        out
    }
}

fn read_ints(nbt: &Compound, key: &str, target: &mut [i32; 4]) {
    *target = [0; 4];
    if let Some(Tag::IntArray(values)) = nbt.get(key) {
        for (t, v) in target.iter_mut().zip(values) {
            *t = *v;
        }
    }
}

/// Whether a block is a campfire (`#campfires` with `lit` and `waterlogged`).
pub fn is_campfire(block: BlockId) -> bool {
    super::decor::block_entity_type(block) == names::block_entity_type::CAMPFIRE
}

/// Fills the campfire behaviours.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if is_campfire(block) {
        b.use_item_on = Some(use_item_on);
    }
}

fn recipes(data: Option<&hybrid_gamedata::GameData>) -> Option<&hybrid_gamedata::GameData> {
    data
}

/// The ticker: `cookTick` while lit, `cooldownTick` otherwise (Vanilla picks the ticker by the
/// `lit` state).
pub fn tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    if state.flag(LIT) {
        cook_tick(level, pos, state);
    } else {
        cooldown_tick(level, pos);
    }
}

/// `cookTick`.
fn cook_tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    let hooks = level.hooks_for(EventKind::CampfireCook);
    let mut changed = false;
    for slot in 0..4 {
        let Some(BlockEntity::Campfire(c)) = level.block_entity_mut(pos) else {
            return;
        };
        let stopped = c.stopped.get(slot).copied().unwrap_or(false);
        let (Some(stack), Some(progress), Some(time)) = (
            c.items.get(slot),
            c.progress.get_mut(slot),
            c.time.get(slot).copied(),
        ) else {
            continue;
        };
        // Paper's `stopCooking`: the slot keeps its progress.
        if stack.is_empty() || stopped {
            continue;
        }
        changed = true;
        *progress += 1;
        if *progress < time {
            continue;
        }
        let input = stack.clone();
        let result = recipes(level.game_data())
            .and_then(|r| {
                r.recipes
                    .cooking_for(CookingKind::Campfire, &input)
                    .map(|r| r.result.clone())
            })
            .unwrap_or_else(|| input.clone());
        // Bukkit's `BlockCookEvent`: a cancelled item stays in its slot, plugins may change
        // the result.
        let result = match &hooks {
            None => result,
            Some(hooks) => {
                let world = HookWorld::of(level);
                match inventory_events::campfire_cook(&**hooks, world, pos, state, &input, result) {
                    Some(result) => result,
                    None => continue,
                }
            }
        };
        if let Some(BlockEntity::Campfire(c)) = level.block_entity_mut(pos)
            && let Some(target) = c.items.get_mut(slot)
        {
            *target = ItemStack::EMPTY;
        }
        super::container::drop_item_stack(level, pos, result);
        level.block_entity_changed(pos);
        level.send_block_updated(pos);
        level.game_event_block(
            events().block_change,
            pos,
            GameEventContext::with_state(None, state),
        );
    }
    if changed {
        super::container::set_changed(level, pos);
        level.block_entities.touch(pos.chunk());
    }
}

/// `cooldownTick`.
fn cooldown_tick(level: &mut Level, pos: BlockPos) {
    let Some(BlockEntity::Campfire(c)) = level.block_entity_mut(pos) else {
        return;
    };
    let mut changed = false;
    for (progress, time) in c.progress.iter_mut().zip(c.time) {
        if *progress > 0 {
            changed = true;
            *progress = (*progress - BURN_COOL_SPEED).clamp(0, time.max(0));
        }
    }
    if changed {
        super::container::set_changed(level, pos);
        level.block_entities.touch(pos.chunk());
    }
}

/// `useItemOn`: food goes on a free slot; shovels douse a lit fire.
fn use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    if matches!(level.block_entity(pos), Some(BlockEntity::Campfire(_)))
        && recipes(level.game_data())
            .is_some_and(|r| r.recipes.is_cooking_input(CookingKind::Campfire, stack))
    {
        if place_food(level, pos, Some(ctx.player), stack) {
            level.award_stat(ctx.player, crate::stats::custom::INTERACT_WITH_CAMPFIRE, 1);
            return ItemInteraction::Done(Interaction::SuccessServer);
        }
        return ItemInteraction::Done(Interaction::Consume);
    }
    let douses = level.game_data().is_some_and(|d| {
        d.tags
            .item(stack.item, hybrid_data::tags::item::DOUSES_CAMPFIRES)
    });
    if douses && state.flag(LIT) {
        level.level_event(None, 1009, pos, 0);
        level.game_event_block(
            events().block_change,
            pos,
            GameEventContext::of(Some(ctx.player)),
        );
        level.set_block_and_update(pos, state.set(LIT, false));
        super::hurt_used_item(level, stack, 1, ctx.player, ctx.hand_slot(), ctx.infinite);
        return ItemInteraction::Done(Interaction::Success);
    }
    ItemInteraction::TryWithEmptyHand
}

/// `placeFood`: one item of `stack` goes on the first free slot.
pub fn place_food(
    level: &mut Level,
    pos: BlockPos,
    source: Option<hybrid_world::entity::EntityId>,
    stack: &mut ItemStack,
) -> bool {
    let Some(data) = recipes(level.game_data()) else {
        return false;
    };
    let Some(recipe) = data.recipes.cooking_for(CookingKind::Campfire, stack) else {
        return false;
    };
    let mut time = recipe.cooking_time;
    let state = level.block(pos);
    // Bukkit's `CampfireStartEvent` once a free slot is found: plugins may change the cook
    // time.
    if let Some(hooks) = level.hooks_for(EventKind::CampfireStart)
        && let Some(BlockEntity::Campfire(c)) = level.block_entity(pos)
        && c.items.iter().any(ItemStack::is_empty)
    {
        time = inventory_events::cook_start(
            &*hooks,
            HookWorld::of(level),
            EventKind::CampfireStart,
            pos,
            state,
            &stack.with_count(1),
            &recipe.id,
            time,
        );
    }
    let Some(BlockEntity::Campfire(c)) = level.block_entity_mut(pos) else {
        return false;
    };
    let Some(slot) = c.items.iter().position(ItemStack::is_empty) else {
        return false;
    };
    if let (Some(item), Some(t), Some(p)) = (
        c.items.get_mut(slot),
        c.time.get_mut(slot),
        c.progress.get_mut(slot),
    ) {
        *t = time;
        *p = 0;
        *item = stack.split(1);
    }
    level.game_event_block(
        events().block_change,
        pos,
        GameEventContext::with_state(source, state),
    );
    level.block_entity_changed(pos);
    level.send_block_updated(pos);
    true
}
