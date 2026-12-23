//! Buckets (`BucketItem`, `MobBucketItem`) with Bukkit's `PlayerBucketEmptyEvent` and
//! `PlayerBucketFillEvent`.

use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::property::{LEVEL, WATERLOGGED};
use hybrid_data::block::{BlockKind, BlockState, ids as blocks};
use hybrid_data::item::ids as items;
use hybrid_protocol::packets::play::serverbound::Hand;

use super::{
    PlayContext, Used, can_place_on, filled_result, held, may_interact, pov_hit, used_stat,
};
use crate::advancements::trigger::{Event, TriggerKind};
use crate::block::sound_id;
use crate::game_events::events;
use crate::item::ItemStack;
use crate::level::{Level, SOUND_NEUTRAL, SOUND_PLAYERS};

/// What a bucket item holds (`BucketItem.content`, mob buckets with their mob).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Content {
    Empty,
    Water,
    Lava,
    Mob(crate::mob::Kind),
}

pub(super) fn bucket_content(id: hybrid_data::item::ItemId) -> Option<Content> {
    use crate::mob::Kind;
    Some(match id {
        _ if id == items::BUCKET => Content::Empty,
        _ if id == items::WATER_BUCKET => Content::Water,
        _ if id == items::LAVA_BUCKET => Content::Lava,
        _ if id == items::COD_BUCKET => Content::Mob(Kind::Cod),
        _ if id == items::SALMON_BUCKET => Content::Mob(Kind::Salmon),
        _ if id == items::PUFFERFISH_BUCKET => Content::Mob(Kind::Pufferfish),
        _ if id == items::TROPICAL_FISH_BUCKET => Content::Mob(Kind::TropicalFish),
        _ if id == items::AXOLOTL_BUCKET => Content::Mob(Kind::Axolotl),
        _ if id == items::TADPOLE_BUCKET => Content::Mob(Kind::Tadpole),
        _ if id == items::SULFUR_CUBE_BUCKET => Content::Mob(Kind::SulfurCube),
        _ => return None,
    })
}

/// The mob of a mob bucket item.
pub(crate) fn mob_bucket_kind(id: hybrid_data::item::ItemId) -> Option<crate::mob::Kind> {
    match bucket_content(id)? {
        Content::Mob(kind) => Some(kind),
        _ => None,
    }
}

/// `BucketItem.use` (and `MobBucketItem`).
pub(super) fn bucket(
    ctx: &mut PlayContext<'_>,
    hand: Hand,
    y_rot: f32,
    x_rot: f32,
    content: Content,
) -> Used {
    let Some((pos, face, _)) = pov_hit(ctx, y_rot, x_rot, content == Content::Empty) else {
        return Used::Pass;
    };
    let player = ctx.actor.entity;
    let stack = held(ctx, hand);
    let relative = pos.relative(face);
    // `level.mayInteract` (spawn protection, world border) and `player.mayUseItemAt`, which
    // tests `can_place_on` against the clicked block.
    let may_build =
        ctx.actor.game_mode != hybrid_config::GameMode::Adventure || can_place_on(ctx, &stack, pos);
    if !may_interact(ctx, pos) || !may_build || !ctx.level.is_loaded(pos) {
        return Used::Fail;
    }
    let sneaking = ctx.actor.sneaking;
    let (hooks, uuid, creative) = (ctx.hooks, ctx.actor.uuid, ctx.actor.creative());
    if ctx.level.level_mut().is_none() {
        return Used::Pass;
    }
    let clicked = ctx.level.block(pos);
    let fluid = match content {
        Content::Lava => Some(blocks::LAVA),
        // `MobBucketItem` of `Fluids.EMPTY`: nothing is placed.
        Content::Mob(crate::mob::Kind::SulfurCube) | Content::Empty => None,
        Content::Water | Content::Mob(_) => Some(blocks::WATER),
    };
    let place_pos =
        if fluid == Some(blocks::WATER) && crate::block::dispenser::is_liquid_container(clicked) {
            pos
        } else {
            relative
        };
    let mut result = if creative {
        stack.clone()
    } else {
        ItemStack::new(items::BUCKET.0, 1)
    };
    if content != Content::Empty {
        let event = BucketUse {
            hooks,
            player: uuid,
            hand,
            fill: false,
            block: place_pos,
            clicked: (pos, face),
        };
        match event.fire(ctx.hook_world(), &stack, result) {
            Some(r) => result = r,
            None => return Used::Cancelled,
        }
    }
    let emptied = if let Content::Mob(kind) = content
        && fluid.is_none()
    {
        // `MobBucketItem.emptyContents` without a fluid: only the empty sound.
        let sound = sound_id(mob_bucket_sound(kind));
        if let Some(level) = ctx.level.level_mut() {
            level.play_block_sound(player, place_pos, sound, SOUND_NEUTRAL, 1.0, 1.0);
        }
        true
    } else {
        fluid.is_some_and(|fluid| {
            ctx.lend_level(|level| {
                level.level_mut().is_some_and(|level| {
                    crate::block::dispenser::empty_bucket_contents_by(
                        level,
                        player,
                        fluid,
                        place_pos,
                        Some((pos, face)),
                        sneaking,
                        match content {
                            Content::Mob(kind) => Some(mob_bucket_sound(kind)),
                            _ => None,
                        },
                    )
                })
            })
        })
    };
    if emptied {
        if let Content::Mob(kind) = content {
            ctx.lend_level(|level| {
                if let Some(level) = level.level_mut() {
                    release_mob(level, kind, &stack, place_pos);
                    level.game_event_at(player, events().entity_place, place_pos);
                }
            });
        }
        if fluid.is_some() {
            ctx.trigger_at(TriggerKind::PLACED_BLOCK, place_pos, |state| {
                Event::PlacedBlock(place_pos, state, stack.clone())
            });
        }
        used_stat(ctx, stack.item);
        filled_result(ctx, hand, result);
        return Used::Success;
    }
    if content == Content::Empty {
        let state = ctx.level.block(pos);
        let mut taken = None;
        if let Some(filled) = fill_result(state, creative) {
            let event = BucketUse {
                hooks,
                player: uuid,
                hand,
                fill: true,
                block: pos,
                clicked: (pos, face),
            };
            match event.fire(ctx.hook_world(), &stack, ItemStack::new(filled.0, 1)) {
                Some(r) => taken = Some(r),
                None => return Used::Cancelled,
            }
        }
        if let Some(taken) = taken
            && ctx.lend_level(|level| {
                level.level_mut().is_some_and(|level| {
                    crate::block::dispenser::pickup_block(level, pos, creative).is_some()
                })
            })
        {
            used_stat(ctx, stack.item);
            let sound = pickup_sound(state);
            let at = ctx.actor.pos;
            if let Some(level) = ctx.level.level_mut() {
                level.play_sound(
                    player,
                    at.x,
                    at.y,
                    at.z,
                    sound_id(sound),
                    SOUND_PLAYERS,
                    1.0,
                    1.0,
                );
            }
            ctx.lend_level(|level| {
                if let Some(level) = level.level_mut() {
                    level.game_event_at(player, events().fluid_pickup, pos);
                }
            });
            filled_result(ctx, hand, taken.clone());
            ctx.trigger(Event::Item(TriggerKind::FILLED_BUCKET, taken));
            return Used::Success;
        }
    }
    Used::Fail
}

/// `BucketPickup.getPickupSound`.
fn pickup_sound(state: BlockState) -> &'static str {
    if state.is(blocks::LAVA) {
        "item.bucket.fill_lava"
    } else if state.is(blocks::POWDER_SNOW) {
        "item.bucket.fill_powder_snow"
    } else {
        "item.bucket.fill"
    }
}

/// `MobBucketItem.emptySound`.
pub(crate) fn mob_bucket_sound(kind: crate::mob::Kind) -> &'static str {
    match kind {
        crate::mob::Kind::Axolotl => "item.bucket.empty_axolotl",
        crate::mob::Kind::Tadpole => "item.bucket.empty_tadpole",
        crate::mob::Kind::SulfurCube => "item.bucket.empty_sulfur_cube",
        _ => "item.bucket.empty_fish",
    }
}

/// `MobBucketItem.spawn`: the mob of the bucket, with the bucket's data, marked as from a
/// bucket, plays its ambient sound.
pub(crate) fn release_mob(
    level: &mut Level,
    kind: crate::mob::Kind,
    stack: &ItemStack,
    pos: BlockPos,
) {
    crate::mob::animal::spawn_from_item(
        level,
        kind,
        stack,
        pos,
        crate::mob::fam::SpawnReason::Bucket,
        true,
        false,
    );
}

/// The bucket `pickup_block` would fill from `state`, without taking it.
fn fill_result(state: BlockState, creative: bool) -> Option<hybrid_data::item::ItemId> {
    match state.block().info().kind {
        BlockKind::LiquidBlock if state.get(LEVEL) == Some(0) => Some(if state.is(blocks::LAVA) {
            items::LAVA_BUCKET
        } else {
            items::WATER_BUCKET
        }),
        BlockKind::LiquidBlock => None,
        BlockKind::PowderSnowBlock => Some(items::POWDER_SNOW_BUCKET),
        BlockKind::BubbleColumnBlock => Some(items::WATER_BUCKET),
        _ if state.is(blocks::BARRIER) && !creative => None,
        _ if state.flag(WATERLOGGED) => Some(items::WATER_BUCKET),
        _ => None,
    }
}

/// A bucket use plugins hear of (`PLAYER_BUCKET`).
struct BucketUse<'h> {
    hooks: &'h dyn crate::hooks::GameHooks,
    player: u128,
    hand: Hand,
    fill: bool,
    /// The block the fluid goes into or comes from.
    block: BlockPos,
    /// The block clicked and its face.
    clicked: (BlockPos, Direction),
}

impl BucketUse<'_> {
    /// Fires the event: `None` when a handler cancelled it, else the stack the hand holds
    /// afterwards (`result`, or what a handler put in its place).
    fn fire(
        &self,
        world: crate::hooks::HookWorld<'_>,
        bucket: &ItemStack,
        result: ItemStack,
    ) -> Option<ItemStack> {
        let kind = crate::hooks::EventKind::PlayerBucket;
        let (clicked, face) = self.clicked;
        let event = crate::player::player_event(self.hooks, world, kind, self.player, |e| {
            e.cause = u32::from(self.fill);
            e.flags = u32::from(self.hand == Hand::OffHand);
            e.pos = self.block;
            e.from = crate::hooks::Place::at(Vec3::new(
                f64::from(clicked.x),
                f64::from(clicked.y),
                f64::from(clicked.z),
            ));
            e.extra = face_code(face);
            e.item = crate::hooks::item_snbt(bucket);
            e.other_item = crate::hooks::item_snbt(&result);
        });
        match event {
            None => Some(result),
            Some(e) if e.cancelled => None,
            Some(e) => Some(
                e.item_out
                    .as_deref()
                    .and_then(crate::hooks::parse_item)
                    .unwrap_or(result),
            ),
        }
    }
}

/// A face as the events number it (Vanilla's `Direction` order).
fn face_code(face: Direction) -> i64 {
    match face {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}
