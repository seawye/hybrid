//! The typed records of the built-in events that the server fires as a
//! [`GameEvent`] named by its kind: which field of the generic record goes where, and
//! which changes of the handlers go back.
//!
//! The fields of the kinds of players and blocks:
//! - `PLAYER_BUCKET`: `entity` the player, `cause` the action, `flags` the hand, `pos` the
//!   block, `from` the clicked block, `extra` the face, `item` the bucket, `other_item` the
//!   result (`item_out` a changed result).
//! - `PLAYER_LOCALE_CHANGE`: `entity` the player, `key` the language.
//! - `PLAYER_PICKUP_ARROW`: `entity` the player, `other` the arrow, `item` its stack.
//! - `PLAYER_EGG_THROW`: `entity` the player, `other` the egg, `flags` hatching (in and out),
//!   `value` the hatches (in and out), `key` the hatching type (a changed one goes back as
//!   the text).
//! - `PLAYER_RECIPE_BOOK_CLICK`: `entity` the player, `key` the recipe, `flags` make all (in
//!   and out).
//! - `PLAYER_ADVANCEMENT_CRITERION`: `entity` the player, `key` the advancement, `text` the
//!   criterion.
//! - `BLOCK_RECEIVE_GAME_EVENT`: `pos` the block, `key` the game event, `other` the source.

use std::fmt::Write as _;

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{BlockPos, Bool, Items, ItemsMut, Uuid};

use super::convert::Conv;
use crate::events::bus::{Handlers, record};
use crate::events::{GameEvent, NewText, TextSlot};

fn u(id: u128) -> Uuid {
    Uuid::from_u128(id)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "health, seconds and forces are f32 in Vanilla"
)]
fn f32_of(v: f64) -> f32 {
    v as f32
}

fn block_pos([x, y, z]: [i32; 3]) -> BlockPos {
    BlockPos { x, y, z }
}

/// Builds the record of `e.kind`, runs `h` on it and takes back
/// the handlers' changes.
pub(crate) fn fire(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let entity = u(e.entity);
    match e.kind {
        event::PLAYER_FOOD_LEVEL_CHANGE => {
            let item = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::PLAYER_FOOD_LEVEL_CHANGE,
                ev::FoodLevelEvent {
                    player: entity,
                    food_level: i32::try_from(e.value).unwrap_or(0),
                    item
                }
            );
            e.value = i64::from(r.food_level);
        }
        event::ENTITY_REGAIN_HEALTH => {
            let r = record!(
                h,
                c,
                event::ENTITY_REGAIN_HEALTH,
                ev::RegainHealthEvent {
                    entity,
                    kind: Conv::key(e.entity_type),
                    amount: f32_of(e.amount),
                    reason: e.cause,
                    fast: Bool::from(e.value != 0)
                }
            );
            e.amount = f64::from(r.amount);
        }
        event::ENTITY_COMBUST => {
            let r = record!(
                h,
                c,
                event::ENTITY_COMBUST,
                ev::CombustEvent {
                    entity,
                    kind: Conv::key(e.entity_type),
                    seconds: f32_of(e.amount),
                    cause: e.cause,
                    combuster: u(e.other),
                    pos: block_pos(e.pos)
                }
            );
            e.amount = f64::from(r.seconds);
        }
        event::ENTITY_SHOOT_BOW => {
            let (bow, consumable) = (conv.item(e.item), conv.item(e.other_item));
            let r = record!(
                h,
                c,
                event::ENTITY_SHOOT_BOW,
                ev::ShootBowEvent {
                    shooter: entity,
                    kind: Conv::key(e.entity_type),
                    bow,
                    consumable,
                    projectile: u(e.other),
                    projectile_kind: Conv::key(e.other_type),
                    hand: e.cause,
                    force: f32_of(e.amount)
                }
            );
            e.other = r.projectile.to_u128();
        }
        event::ENTITY_LOAD_CROSSBOW => {
            let crossbow = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::ENTITY_LOAD_CROSSBOW,
                ev::LoadCrossbowEvent {
                    entity,
                    kind: Conv::key(e.entity_type),
                    crossbow,
                    hand: e.cause,
                    consume: Bool::from(e.flags != 0)
                }
            );
            e.flags = u32::from(r.consume != 0);
        }
        event::ENTITY_CHANGE_BLOCK => {
            let (world, state) = (conv.world(e.world), conv.state_or(e.block_state, e.state));
            record!(
                h,
                c,
                event::ENTITY_CHANGE_BLOCK,
                ev::ChangeBlockEvent {
                    world,
                    entity,
                    kind: Conv::key(e.entity_type),
                    pos: block_pos(e.pos),
                    state
                }
            );
        }
        event::POTION_SPLASH | event::AREA_EFFECT_CLOUD_APPLY => potion_splash(e, text, c, h),
        _ => more(e, text, c, conv, h),
    }
}

/// `POTION_SPLASH` and `AREA_EFFECT_CLOUD_APPLY`: the entities in reach and their intensities
/// from `uuid=intensity;...` (UUIDs as 32 hex digits); changed intensities go back in the same
/// form.
fn potion_splash(e: &GameEvent<'_>, text: &mut TextSlot, c: &mut bool, h: Handlers<'_>) {
    let (entities, mut intensities) = affected(e.text);
    let before = intensities.clone();
    record!(
        h,
        c,
        e.kind,
        ev::PotionSplashEvent {
            potion: u(e.entity),
            shooter: u(e.other),
            entities: Items::new(&entities),
            intensities: ItemsMut {
                ptr: intensities.as_mut_ptr(),
                len: intensities.len()
            },
        }
    );
    if intensities != before {
        let mut out = String::new();
        for (id, i) in entities.iter().zip(&intensities) {
            if !out.is_empty() {
                out.push(';');
            }
            let _ = write!(out, "{:032x}={i}", id.to_u128());
        }
        text.set(NewText::Plain(out));
    }
}

/// The entities and intensities of `uuid=intensity;...`; malformed entries are skipped.
fn affected(text: &str) -> (Vec<Uuid>, Vec<f64>) {
    text.split(';')
        .filter_map(|entry| {
            let (id, intensity) = entry.split_once('=')?;
            let id = u128::from_str_radix(id.trim(), 16).ok()?;
            Some((u(id), intensity.trim().parse::<f64>().ok()?))
        })
        .unzip()
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a block coordinate carried as a float"
)]
fn block_of([x, y, z]: [f64; 3]) -> BlockPos {
    BlockPos {
        x: x.floor() as i32,
        y: y.floor() as i32,
        z: z.floor() as i32,
    }
}

/// The kinds of players and blocks: buckets, locales, arrows, eggs, the recipe book,
/// advancement criteria, sculk listeners.
fn more(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let player = u(e.entity);
    match e.kind {
        event::PLAYER_BUCKET => {
            let (world, bucket, result) = (
                conv.world(e.world),
                conv.item(e.item),
                conv.item(e.other_item),
            );
            let before = conv.snbt(result);
            let r = record!(
                h,
                c,
                event::PLAYER_BUCKET,
                ev::BucketEvent {
                    world,
                    player,
                    action: e.cause,
                    hand: e.flags,
                    pos: block_pos(e.pos),
                    clicked: block_of(e.from.pos),
                    face: u32::try_from(e.extra).unwrap_or(0),
                    bucket,
                    result
                }
            );
            let now = conv.snbt(r.result);
            if now != before {
                // `{}` is the empty stack.
                e.item_out = Some(now.unwrap_or_else(|| "{}".to_owned()));
            }
        }
        event::PLAYER_LOCALE_CHANGE => {
            record!(
                h,
                c,
                event::PLAYER_LOCALE_CHANGE,
                ev::LocaleChangeEvent {
                    player,
                    locale: hybrid_abi::Str::new(e.key)
                }
            );
        }
        event::PLAYER_PICKUP_ARROW => {
            let (world, item) = (conv.world(e.world), conv.item(e.item));
            record!(
                h,
                c,
                event::PLAYER_PICKUP_ARROW,
                ev::PickupArrowEvent {
                    world,
                    player,
                    arrow: u(e.other),
                    item
                }
            );
        }
        event::PLAYER_EGG_THROW => egg_throw(e, text, c, conv, h),
        event::PLAYER_RECIPE_BOOK_CLICK => {
            let r = record!(
                h,
                c,
                event::PLAYER_RECIPE_BOOK_CLICK,
                ev::RecipeBookClickEvent {
                    player,
                    recipe: hybrid_abi::Str::new(e.key),
                    make_all: e.flags
                }
            );
            e.flags = u32::from(r.make_all != 0);
        }
        event::PLAYER_ADVANCEMENT_CRITERION => {
            record!(
                h,
                c,
                event::PLAYER_ADVANCEMENT_CRITERION,
                ev::AdvancementCriterionEvent {
                    player,
                    advancement: hybrid_abi::Str::new(e.key),
                    criterion: hybrid_abi::Str::new(e.text)
                }
            );
        }
        event::BLOCK_RECEIVE_GAME_EVENT => {
            let world = conv.world(e.world);
            record!(
                h,
                c,
                event::BLOCK_RECEIVE_GAME_EVENT,
                ev::BlockGameEvent {
                    world,
                    pos: block_pos(e.pos),
                    event: Conv::key(e.key),
                    source: u(e.other)
                }
            );
        }
        _ => super::client::fire(e, text, c, conv, h),
    }
}

/// `PLAYER_EGG_THROW`: hatching, the count and the type go back.
fn egg_throw(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let world = conv.world(e.world);
    let r = record!(
        h,
        c,
        event::PLAYER_EGG_THROW,
        ev::EggThrowEvent {
            world,
            player: u(e.entity),
            egg: u(e.other),
            hatching: e.flags,
            hatches: u32::try_from(e.value).unwrap_or(0),
            hatch_type: Conv::key(e.key)
        }
    );
    e.flags = u32::from(r.hatching != 0);
    e.value = i64::from(r.hatches);
    if r.hatch_type != Conv::key(e.key)
        && let Some(name) = crate::api::keys::name(r.hatch_type)
    {
        text.set(NewText::Plain(name.to_owned()));
    }
}
