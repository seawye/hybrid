//! Block placement, spawn eggs on spawners, item use in the air and dropping the held item.

use super::super::sink::PacketSink;
use super::{
    Digging, LevelReader, PlayContext, Swing, any_block_use, apply_block_state_component,
    dig_events, events_ids, hand_index, is_game_master_block, item_use,
};
use crate::advancements::trigger::{Event, TriggerKind};
use crate::block::place::{self, PlaceContext};
use crate::inventory::Drop;
use crate::item::{self, ItemStack};
use crate::level::update;
use crate::player::world::SoundSource;
use crate::stats::{Stat, StatType};
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_config::GameMode;
use hybrid_data::block::property::{AGE, HAS_BOOK, HAS_RECORD, TEST_BLOCK_MODE, WATERLOGGED};
use hybrid_data::block::{BlockKind, BlockState};
use hybrid_protocol::components::ids;
use hybrid_protocol::packets::play::serverbound::Hand;

impl Digging {
    /// `BlockItem.place`.
    pub(super) fn place_block(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        stack: &ItemStack,
        place_ctx: &PlaceContext,
    ) -> bool {
        // `canSurvive` with the light the placement rules take as met: crops and pitcher
        // pods need light 8, mushrooms less than 13 (`getRawBrightness(pos, 0)`).
        use hybrid_block::{Class, class_of_block};
        let target = place_ctx.pos;
        if target.y < ctx.level.min_y() || target.y > ctx.level.max_y() {
            return false;
        }
        if !ctx.level.is_loaded(target) {
            return false;
        }
        let existing = ctx.level.block(target);
        if !place_ctx.replace_clicked && !place::can_be_replaced(existing, place_ctx) {
            return false;
        }
        // `GameMasterBlockItem.getPlacementState`: no state without game master rights.
        if hybrid_data::item::ItemId(stack.item)
            .block()
            .is_some_and(|b| is_game_master_block(b.default_state()))
            && !crate::block::technical::can_use_game_master_blocks(
                ctx.actor.creative(),
                ctx.actor.permission_level,
            )
        {
            return false;
        }
        let Some(mut state) =
            place::state_for_placement(Some(ctx.data), place_ctx, &LevelReader(&*ctx.level))
        else {
            // The head's age is drawn before the placement turns out not to survive.
            if place::draws_growing_plant_age(place_ctx, &LevelReader(&*ctx.level)) {
                let _ = ctx.level.random_int(25);
            }
            return false;
        };
        state = placement_extras(ctx, stack, place_ctx, state);
        // `GameMasterBlockItem.getPlacementState`: only creative operators.
        if is_game_master_block(state) && !(ctx.actor.creative() && ctx.actor.permission_level >= 2)
        {
            return false;
        }
        // `LecternBlock.getStateForPlacement`: a game master's lectern with a `Book` in its
        // block entity data is placed with the book.
        if state.block() == hybrid_data::block::ids::LECTERN
            && crate::block::technical::can_use_game_master_blocks(
                ctx.actor.creative(),
                ctx.actor.permission_level,
            )
            && crate::level::block_entity::block_entity_data_contains(stack, "Book")
            && let Some(with) = state.with(HAS_BOOK, true)
        {
            state = with;
        }
        // `TestBlock.getStateForPlacement`: the mode of the item's block state.
        if state.block() == hybrid_data::block::ids::TEST_BLOCK
            && let Some(placed) = apply_block_state_component(stack, state)
            && let Some(with) = placed
                .get(TEST_BLOCK_MODE)
                .and_then(|m| state.with(TEST_BLOCK_MODE, m))
        {
            state = with;
        }
        let mut buildable = true;
        if let Some(level) = ctx.level.level_mut() {
            state = crate::block::creaking_heart::placement_state(level, state, target);
            if matches!(
                class_of_block(state.block()),
                Class::Crop | Class::Mushroom | Class::PitcherCrop
            ) && !level.can_survive(state, target)
            {
                buildable = false;
            }
        }
        buildable = buildable && ctx.level.is_unobstructed(state, target);
        let allowed = dig_events::can_build(ctx, target, state, hand_index(hand), buildable);
        if !allowed.unwrap_or(buildable) {
            // Bukkit's `BlockCanBuildEvent` turned a placement the client predicted down.
            self.plugin_denied |= buildable;
            return false;
        }
        // As on Paper, the block goes over whatever the `BlockCanBuildEvent`'s handlers left
        // at the target: that is the block it replaces.
        let existing = ctx.level.block(target);
        let placed = crate::hooks::BlockPlaced {
            against: target.relative(place_ctx.face.opposite()),
            hand: hand_index(hand),
            item: stack,
        };
        if !ctx.allow_place(target, state, &placed) {
            // Paper reverts the placed block to the replaced one (`CraftBlockState.update(true,
            // false)`), over what the handlers wrote there.
            if ctx.level.block(target) != existing {
                ctx.level.set_block(target, existing, update::CLIENTS);
            }
            self.plugin_denied = true;
            return false;
        }
        // Paper fires `BlockPlaceEvent` with the block placed already: what the handlers wrote at
        // the target (the placed block again, turned or replaced) stays, and the item is used.
        let written = ctx.level.block(target);
        if written != existing {
            if written.block() != state.block() {
                consume(ctx, hand, stack, false);
                return true;
            }
            state = written;
            if let Some(level) = ctx.level.level_mut() {
                level.update_neighbors_at(target, existing.block());
            }
        } else if !ctx.lend_level(|level| level.set_block(target, state, update::ALL_IMMEDIATE)) {
            return false;
        }
        // `placedState.is(block)`: the block components, `setPlacedBy` and `PLACED_BLOCK` only
        // while the placed block is still there (not for concrete powder that hardened or TNT
        // that primed at once).
        let still_there = ctx.level.block(target).block() == state.block();
        if still_there {
            state = place_still_there(ctx, stack, place_ctx, target, state);
        }
        let placed = ctx.level.block(target);
        set_placed_by(ctx, stack, target, state, placed);
        if placed.block() == state.block() {
            ctx.lend_level(|level| level.placed_by(target, placed));
        }
        if still_there {
            ctx.trigger_at(TriggerKind::PLACED_BLOCK, target, |state| {
                Event::PlacedBlock(target, state, stack.clone())
            });
        }
        let sound = placed.block().sound();
        // `SolidBucketItem`: its own place sound, the empty bucket stays in the hand.
        let solid_bucket = stack.item == hybrid_data::item::ids::POWDER_SNOW_BUCKET.0;
        ctx.level.play_sound(
            Some(ctx.actor.network_id),
            Vec3::new(
                f64::from(target.x) + 0.5,
                f64::from(target.y) + 0.5,
                f64::from(target.z) + 0.5,
            ),
            if solid_bucket {
                crate::block::sound_id("item.bucket.empty_powder_snow")
            } else {
                sound.place_sound
            },
            SoundSource::Blocks,
            (sound.volume + 1.0) / 2.0,
            sound.pitch * 0.8,
        );
        let player = ctx.actor.entity;
        ctx.lend_level(|level| {
            level.game_event(events_ids().block_place, target, player, Some(placed));
        });
        consume(ctx, hand, stack, solid_bucket);
        true
    }

    /// `SpawnEggItem.useOn` on a spawner: the spawner spawns the egg's mob (`None` when the
    /// block is no spawner or the item no spawn egg).
    pub(super) fn spawn_egg_on_spawner(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        pos: BlockPos,
        stack: &ItemStack,
        sink: &dyn PacketSink,
    ) -> Option<bool> {
        let name = item::item_id(stack).name();
        let entity = name.strip_suffix("_spawn_egg")?;
        if ctx.actor.game_mode == GameMode::Adventure && !item_use::can_place_on(ctx, stack, pos) {
            return Some(false);
        }
        let player = ctx.actor.entity;
        let level = ctx.level.level_mut()?;
        // `instanceof Spawner`: mob spawners and trial spawners.
        if !matches!(
            level.block_entity(pos),
            Some(
                crate::level::BlockEntity::Spawner(_) | crate::level::BlockEntity::TrialSpawner(_)
            )
        ) {
            return None;
        }
        // `EntityType.canSpawn`: monsters not in Peaceful.
        if level.spawner_env.difficulty == crate::rules::Difficulty::Peaceful
            && !crate::mob::spawn::allowed_in_peaceful(entity.trim_start_matches("minecraft:"))
        {
            return Some(false);
        }
        if !level.spawner_env.spawner_blocks_work {
            sink.send(&hybrid_protocol::packets::play::clientbound::SystemChat {
                content: hybrid_protocol::text::Component::translatable_args(
                    "advMode.notEnabled.spawner",
                    Vec::new(),
                ),
                overlay: false,
            });
            return Some(false);
        }
        // An operator's egg with `entity_data` sets the whole entity data.
        let extra = (ctx.actor.permission_level > 0)
            .then(|| {
                use hybrid_protocol::components::ids;
                hybrid_protocol::components_nbt::to_nbt(
                    ids::ENTITY_DATA,
                    stack.component(ids::ENTITY_DATA)?,
                    &hybrid_protocol::item::InstalledRegistries,
                )
                .ok()
            })
            .flatten();
        let mut random = level.random().clone();
        if let Some(crate::level::BlockEntity::Spawner(spawner)) = level.block_entity_mut(pos) {
            match &extra {
                Some(hybrid_nbt::Tag::Compound(data)) => {
                    spawner.set_entity_data(entity, data, &mut random);
                }
                _ => spawner.set_entity_id(entity, &mut random),
            }
        }
        *level.random() = random;
        if matches!(
            level.block_entity(pos),
            Some(crate::level::BlockEntity::TrialSpawner(_))
        ) {
            let extra = match &extra {
                Some(hybrid_nbt::Tag::Compound(data)) => data.clone(),
                _ => hybrid_nbt::Compound::new(),
            };
            crate::block::trial_spawner::set_entity_id(level, pos, entity, &extra);
        }
        level.block_entity_changed(pos);
        level.game_event_at(player, crate::game_events::events().block_change, pos);
        if !ctx.actor.creative() {
            let mut held = item_use::held(ctx, hand);
            held.shrink(1);
            item_use::set_held(ctx, hand, held);
        }
        ctx.award_stat(Stat::of(StatType::Used, stack.item), 1);
        self.item_used = true;
        ctx.trigger_at(TriggerKind::ITEM_USED_ON_BLOCK, pos, |state| {
            Event::ItemUsedOnBlock(pos, state, stack.clone())
        });
        any_block_use(ctx, hand, pos, self.use_before);
        Some(true)
    }

    /// `handleUseItem` (`ServerPlayerGameMode.useItem`) of the items whose use needs only the
    /// world: buckets, glass bottles, lily pads and frogspawn, swappable equipment. Returns
    /// whether the item was handled here (else the world's entity handlers use it).
    pub fn use_item(
        &mut self,
        ctx: &mut PlayContext<'_>,
        hand: Hand,
        sequence: i32,
        y_rot: f32,
        x_rot: f32,
    ) -> bool {
        self.ack(sequence.max(0));
        self.plugin_denied = false;
        if ctx.actor.game_mode == GameMode::Spectator {
            return false;
        }
        if !ctx.interact_event(crate::hooks::codes::interact::USE_ITEM, hand, None) {
            // A plugin cancelled the use: nothing uses the item.
            self.plugin_denied = true;
            return true;
        }
        let y_rot = hybrid_base::math::wrap_degrees_f(y_rot);
        let x_rot = hybrid_base::math::wrap_degrees_f(x_rot);
        match item_use::use_item(ctx, hand, y_rot, x_rot) {
            None => false,
            Some(item_use::UseAir::Done(result)) => {
                self.plugin_denied |= result == item_use::Used::Cancelled;
                if result == item_use::Used::Success {
                    ctx.swings.push((hand, Swing::Use));
                }
                true
            }
            Some(item_use::UseAir::PlaceOnWater(pos, face, hit)) => {
                // `BlockItem.useOn` with the hit moved onto the block above the water.
                let stack = item_use::held(ctx, hand);
                let place_ctx = PlaceContext::new(
                    pos,
                    face,
                    hit,
                    false,
                    y_rot,
                    x_rot,
                    ctx.actor.sneaking,
                    item::item_id(&stack),
                    &LevelReader(&*ctx.level),
                );
                if let Some(place_ctx) =
                    place::update_placement_context(&place_ctx, &LevelReader(&*ctx.level))
                    && self.place_block(ctx, hand, &stack, &place_ctx)
                {
                    ctx.swings.push((hand, Swing::Use));
                }
                true
            }
        }
    }

    /// Whether a plugin cancelled the last use the client predicted (once): the inventory is
    /// sent again then.
    pub fn take_plugin_denied(&mut self) -> bool {
        std::mem::take(&mut self.plugin_denied)
    }

    /// `drop(boolean all)` (Q / Ctrl+Q).
    pub fn drop_selected(&mut self, ctx: &mut PlayContext<'_>, all: bool) {
        if ctx.actor.game_mode == GameMode::Spectator {
            return;
        }
        let stack = ctx.inventory.drop_selected(all);
        if !stack.is_empty() {
            ctx.drops.push(Drop {
                stack,
                thrown: true,
            });
        }
    }

    /// The block change sequence to acknowledge this tick, reset afterwards.
    pub fn take_ack(&mut self) -> Option<i32> {
        let ack = self.ack_up_to;
        self.ack_up_to = -1;
        (ack > -1).then_some(ack)
    }
}

/// The state tweaks of `getStateForPlacement` that draw from the level random or touch the
/// level: paths, growing plant heads and corals.
fn placement_extras(
    ctx: &mut PlayContext<'_>,
    stack: &ItemStack,
    place_ctx: &PlaceContext,
    mut state: BlockState,
) -> BlockState {
    let target = place_ctx.pos;
    // `PathBlock.getStateForPlacement`: a path that cannot survive is dirt and pushes the
    // entities in its top sixteenth up.
    if state.block() == hybrid_data::block::ids::DIRT
        && hybrid_data::item::ItemId(stack.item)
            .block()
            .is_some_and(|b| b.info().kind == hybrid_data::block::BlockKind::PathBlock)
        && let Some(level) = ctx.level.level_mut()
    {
        crate::block::contact::push_entities_up(level, place_ctx.pos, 15.0 / 16.0);
    }
    // `GrowingPlantHeadBlock.getStateForPlacement`: a new head gets a random age.
    {
        use hybrid_data::block::ids;

        if [
            ids::KELP,
            ids::WEEPING_VINES,
            ids::TWISTING_VINES,
            ids::CAVE_VINES,
        ]
        .contains(&state.block())
        {
            let age = ctx.level.random_int(25);
            state = state.set(AGE, age);
        }
    }
    // `CoralBlock.getStateForPlacement`: without water next to it the die tick is scheduled
    // (`scanForWater`).
    if hybrid_block::class_of_block(state.block()) == hybrid_block::Class::Coral
        && !Direction::ALL
            .iter()
            .any(|&d| crate::mob::is_water(ctx.level.block(target.relative(d))))
    {
        let delay = ctx.level.random_int(40).saturating_add(60);
        if let Some(level) = ctx.level.level_mut() {
            level.schedule_block_tick(target, state.block(), delay);
        }
    }
    state
}

/// `placedState.is(block)` of `BlockItem.place`: the block state component and the extra
/// blocks of the placed block.
fn place_still_there(
    ctx: &mut PlayContext<'_>,
    stack: &ItemStack,
    place_ctx: &PlaceContext,
    target: BlockPos,
    mut state: BlockState,
) -> BlockState {
    if let Some(updated) = apply_block_state_component(stack, state) {
        ctx.level.set_block(target, updated, update::CLIENTS);
        state = updated;
    }
    let mut extra = Vec::new();
    place::placed_extra(
        state,
        target,
        place_ctx,
        &LevelReader(&*ctx.level),
        &mut extra,
    );
    for (p, s) in extra {
        ctx.level.set_block(p, s, update::ALL);
    }
    if state.block().info().kind == BlockKind::MossyCarpetBlock {
        // The topper draws one boolean per side that can hang down; which sides can is
        // fixed by the level, so count them first, then draw from the level random.
        let mut sides = 0u8;
        place::mossy_carpet_topper(state, target, &LevelReader(&*ctx.level), &mut || {
            sides = sides.saturating_add(1);
            false
        });
        let draws: Vec<bool> = (0..sides).map(|_| ctx.level.random_boolean()).collect();
        let mut draws = draws.into_iter();
        if let Some(topper) =
            place::mossy_carpet_topper(state, target, &LevelReader(&*ctx.level), &mut || {
                draws.next().unwrap_or(false)
            })
        {
            ctx.level
                .set_block(target.relative(Direction::Up), topper, update::ALL);
        }
    }
    state
}

/// Uses one of the placed item (a solid bucket leaves the empty bucket), outside creative. As
/// on Paper, only while the hand still holds `stack`, the stack the placement started with:
/// a stack the event handlers put in the hand stays as they left it.
fn consume(ctx: &mut PlayContext<'_>, hand: Hand, stack: &ItemStack, solid_bucket: bool) {
    if ctx.actor.creative() {
        return;
    }
    let slot = match hand {
        Hand::MainHand => ctx.inventory.selected_item_mut(),
        Hand::OffHand => Some(&mut ctx.inventory.offhand),
    };
    if let Some(slot) = slot.filter(|slot| **slot == *stack) {
        slot.shrink(1);
        if solid_bucket {
            *slot = ItemStack::new(hybrid_data::item::ids::BUCKET.0, 1);
        }
    }
}

/// The block entity data, the block components and `Block.setPlacedBy` of the placed block.
fn set_placed_by(
    ctx: &mut PlayContext<'_>,
    stack: &ItemStack,
    target: BlockPos,
    state: BlockState,
    placed: BlockState,
) {
    if placed.block() != state.block() {
        return;
    }
    let actor = ctx.actor;
    ctx.lend_level(|level| {
        let Some(level) = level.level_mut() else {
            return;
        };
        // `BlockItem.updateCustomBlockEntityTag`, `updateBlockEntityComponents` and
        // `Block.setPlacedBy`.
        crate::level::block_entity::apply_block_entity_data(
            level,
            target,
            stack,
            crate::block::technical::can_use_game_master_blocks(
                actor.creative(),
                actor.permission_level,
            ),
        );
        crate::level::block_entity::apply_components(level, target, stack);
        crate::block::redstone::set_placed_by(level, placed, target);
        crate::block::crafter::set_placed_by(level, placed, target);
        crate::block::technical::command_block::set_placed_by(
            level,
            placed,
            target,
            stack.component(ids::BLOCK_ENTITY_DATA).is_some(),
        );
        if placed.block() == hybrid_data::block::ids::STRUCTURE_BLOCK {
            crate::block::technical::structure_block::set_placed_by(level, target, actor.entity);
        }
        if placed.block() == hybrid_data::block::ids::TRIPWIRE_HOOK {
            crate::block::tripwire::hook_set_placed_by(level, target, placed);
        }
        // `JukeboxBlock.setPlacedBy`: a record in the item's block entity data.
        if placed.block() == hybrid_data::block::ids::JUKEBOX
            && crate::level::block_entity::block_entity_data_contains(stack, "RecordItem")
            && let Some(with) = placed.with(HAS_RECORD, true)
        {
            level.set_block(target, with, crate::level::update::CLIENTS);
        }
        // `DriedGhastBlock.setPlacedBy`: its own sound to everyone.
        if placed.block() == hybrid_data::block::ids::DRIED_GHAST {
            let sound = if placed.get(WATERLOGGED) == Some(true) {
                "block.dried_ghast.place_in_water"
            } else {
                "block.dried_ghast.place"
            };
            let sound = crate::block::sound_id(sound);
            level.play_block_sound(None, target, sound, crate::output::SOUND_BLOCKS, 1.0, 1.0);
        }
        // `SignBlock.setPlacedBy`: the editor of the front opens unless the sign is waxed
        // or its front has text that is not plain.
        if crate::block::sign::is_sign(placed.block())
            && let Some(player) = actor.entity
            && let Some(crate::level::BlockEntity::Sign(sign)) = level.block_entity(target)
            && !sign.waxed
            && sign.front.has_editable_text()
            && crate::block::sign::open_allowed(level, player, target, true, true)
            && let Some(crate::level::BlockEntity::Sign(sign)) = level.block_entity_mut(target)
        {
            sign.editor = Some(actor.uuid);
            level.request_sign_editor(player, target, true);
        }
    });
}
