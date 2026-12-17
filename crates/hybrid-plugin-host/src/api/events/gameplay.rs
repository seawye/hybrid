//! The typed records of the gameplay events (`hybrid.events` 1.4) that the
//! server fires as a [`GameEvent`] named by its kind. The fields:
//! - `ENTITY_EXHAUSTION`: `entity` the player, `cause` the reason, `amount` the exhaustion (in
//!   and out).
//! - `ITEM_DAMAGE`: `entity`, `item`, `value` the damage (in and out), `extra` the damage
//!   before Unbreaking.
//! - `ITEM_BREAK`: `entity`, `item`.
//! - `PLAYER_ITEM_MEND`: `entity` the player, `item`, `cause` the equipment slot, `other` the
//!   orb, `value` the repair (in and out), `extra` the experience.
//! - `PLAYER_LEVEL_CHANGE`: `entity` the player, `value` the old level, `extra` the new one.
//! - `ENTITY_TOGGLE`: `entity`, `cause` the toggle, `flags` 1 when it starts.
//! - `ITEM_DESPAWN`: `entity`.
//! - `ENTITY_MERGE`: `entity` the one that goes, `other` the one that stays.
//! - `PRE_CREATURE_SPAWN`: `entity_type` the mob's type, `to` where, `cause` the spawn reason,
//!   `pos` the spawner, `flags` abort (in and out).
//! - `ENTITY_POTION_EFFECT` (1.4): `entity`, `key` the effect, `cause`, `source`; the old
//!   effect in `pos` (amplifier, duration, flags with bit 8 set when present), the new one in
//!   `value`, `extra` and the low 9 bits of `flags`; `flags` bits 12 to 15 the action, bit 16
//!   replace (in and out).
//! - `GAMEPLAY_ACTION`, `ENTITY_AIR_CHANGE`, `ENTITY_WORLD_CHANGE` (1.4) and the action kinds of
//!   2.16 (`CLIENT_TICK_END` to `ENTITY_PATHFIND`), 2.22 (`ENDERMAN_ATTACK_PLAYER`,
//!   `ENTITY_INSIDE_BLOCK`) and 2.23 (`SLIME_PATHFIND`, `PLAYER_NATURAL_SPAWN`): `flags` bits 24 on the action, the low 24 bits its flags (in
//!   and out); `to`, `amount` and `value` in and out; the other fields as the action says.
//! - `EQUIPMENT_CHANGE` (1.8): `entity`, `text` the slots (`EquipmentSlot` ordinals separated
//!   by spaces), `other_item` and `item` SNBT lists of the old and new stacks in that order
//!   (`{}` for none).

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{BlockPos, Uuid};

use super::convert::Conv;
use crate::events::GameEvent;
use crate::events::bus::{Handlers, record};

fn u(id: u128) -> Uuid {
    Uuid::from_u128(id)
}

fn int(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

/// Builds the record of a gameplay event, runs `h` on it and takes back the
/// handlers' changes.
pub(crate) fn fire(e: &mut GameEvent<'_>, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) {
    let (entity, kind) = (u(e.entity), Conv::key(e.entity_type));
    match e.kind {
        event::ENTITY_EXHAUSTION => {
            #[allow(clippy::cast_possible_truncation, reason = "exhaustion is f32")]
            let amount = e.amount as f32;
            let r = record!(
                h,
                c,
                event::ENTITY_EXHAUSTION,
                ev::ExhaustionEvent {
                    player: entity,
                    reason: e.cause,
                    amount
                }
            );
            e.amount = f64::from(r.amount);
        }
        event::ITEM_DAMAGE => {
            let item = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::ITEM_DAMAGE,
                ev::ItemDamageEvent {
                    entity,
                    kind,
                    item,
                    damage: int(e.value),
                    original: int(e.extra)
                }
            );
            e.value = i64::from(r.damage);
        }
        event::ITEM_BREAK => {
            let item = conv.item(e.item);
            record!(
                h,
                c,
                event::ITEM_BREAK,
                ev::EntityItemEvent { entity, kind, item }
            );
        }
        event::PLAYER_ITEM_MEND => {
            let item = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::PLAYER_ITEM_MEND,
                ev::ItemMendEvent {
                    player: entity,
                    item,
                    slot: e.cause,
                    orb: u(e.other),
                    repair: int(e.value),
                    experience: int(e.extra)
                }
            );
            e.value = i64::from(r.repair);
        }
        event::PLAYER_LEVEL_CHANGE => {
            record!(
                h,
                c,
                event::PLAYER_LEVEL_CHANGE,
                ev::LevelChangeEvent {
                    player: entity,
                    old_level: int(e.value),
                    new_level: int(e.extra)
                }
            );
        }
        _ => more(e, c, conv, h),
    }
}

fn more(e: &mut GameEvent<'_>, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) {
    let (entity, kind) = (u(e.entity), Conv::key(e.entity_type));
    match e.kind {
        event::ENTITY_TOGGLE => {
            record!(
                h,
                c,
                event::ENTITY_TOGGLE,
                ev::EntityToggleEvent {
                    entity,
                    kind,
                    toggle: e.cause,
                    on: e.flags & 1
                }
            );
        }
        event::ITEM_DESPAWN => {
            record!(h, c, event::ITEM_DESPAWN, ev::EntityEvent { entity, kind });
        }
        event::ENTITY_MERGE => {
            record!(
                h,
                c,
                event::ENTITY_MERGE,
                ev::MergeEvent {
                    entity,
                    kind,
                    target: u(e.other)
                }
            );
        }
        event::PRE_CREATURE_SPAWN => {
            let at = conv.location(e.to);
            let spawner = BlockPos {
                x: e.pos[0],
                y: e.pos[1],
                z: e.pos[2],
            };
            let r = record!(
                h,
                c,
                event::PRE_CREATURE_SPAWN,
                ev::PreSpawnEvent {
                    kind,
                    at,
                    reason: e.cause,
                    spawner,
                    abort: e.flags & 1
                }
            );
            e.flags = r.abort & 1;
        }
        _ => gameplay_2_4(e, c, conv, h),
    }
}

fn gameplay_2_4(e: &mut GameEvent<'_>, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) {
    let (entity, kind) = (u(e.entity), Conv::key(e.entity_type));
    match e.kind {
        event::ENTITY_POTION_EFFECT => {
            #[allow(clippy::cast_sign_loss, reason = "the flags of the old effect")]
            let old_flags = e.pos[2] as u32;
            let new_flags = e.flags & 0x1FF;
            let r = record!(
                h,
                c,
                event::ENTITY_POTION_EFFECT,
                ev::PotionEffectEvent {
                    entity,
                    kind,
                    effect: Conv::key(e.key),
                    action: (e.flags >> 12) & 0xF,
                    cause: e.cause,
                    source: u(e.source),
                    had_old: (old_flags >> 8) & 1,
                    old_amplifier: e.pos[0],
                    old_duration: e.pos[1],
                    old_flags: old_flags & 0xFF,
                    has_new: (new_flags >> 8) & 1,
                    new_amplifier: int(e.value),
                    new_duration: int(e.extra),
                    new_flags: new_flags & 0xFF,
                    replace: (e.flags >> 16) & 1
                }
            );
            e.flags = (e.flags & !(1 << 16)) | ((r.replace & 1) << 16);
        }
        event::GAMEPLAY_ACTION
        | event::ENTITY_AIR_CHANGE
        | event::ENTITY_WORLD_CHANGE
        | event::CLIENT_TICK_END
        | event::ENTITY_MOVE
        | event::PLAYER_CHUNK_SEND
        | event::ENTITY_COLLIDE
        | event::ENTITY_EFFECT_TICK
        | event::ENTITY_JUMP
        | event::ENTITY_PATHFIND
        | event::ENDERMAN_ATTACK_PLAYER
        | event::ENTITY_INSIDE_BLOCK
        | event::SLIME_PATHFIND
        | event::PLAYER_NATURAL_SPAWN => {
            let (item, other_item) = (conv.item(e.item), conv.item(e.other_item));
            let (from, to) = (conv.location(e.from), conv.location(e.to));
            let r = record!(
                h,
                c,
                e.kind,
                ev::ActionEvent {
                    action: e.flags >> 24,
                    entity,
                    kind,
                    other: u(e.other),
                    other_kind: Conv::key(e.other_type),
                    holder: u(e.source),
                    cause: e.cause,
                    key: Conv::key(e.key),
                    item,
                    other_item,
                    pos: BlockPos {
                        x: e.pos[0],
                        y: e.pos[1],
                        z: e.pos[2],
                    },
                    from,
                    to,
                    amount: e.amount,
                    value: int(e.value),
                    extra: int(e.extra),
                    flags: e.flags & 0x00FF_FFFF
                }
            );
            e.to = super::convert::from_location(r.to);
            e.amount = r.amount;
            e.value = i64::from(r.value);
            e.flags = (e.flags & 0xFF00_0000) | (r.flags & 0x00FF_FFFF);
        }
        event::EQUIPMENT_CHANGE => {
            let (old, new) = (stacks(conv, e.other_item), stacks(conv, e.item));
            let changes: Vec<ev::EquipmentChange> = e
                .text
                .split_ascii_whitespace()
                .zip(old.into_iter().zip(new))
                .map(|(slot, (old_item, new_item))| ev::EquipmentChange {
                    slot: slot.parse().unwrap_or(u32::MAX),
                    old_item,
                    new_item,
                })
                .collect();
            record!(
                h,
                c,
                event::EQUIPMENT_CHANGE,
                ev::EquipmentChangeEvent {
                    entity,
                    kind,
                    changes: hybrid_abi::Items::new(&changes)
                }
            );
        }
        _ => {}
    }
}

/// The stacks of an SNBT list in order, empty ones (`{}`) included.
fn stacks(conv: &mut Conv, snbt: &str) -> Vec<hybrid_abi::ItemStack> {
    let Ok(hybrid_nbt::Tag::List(list)) = hybrid_nbt::snbt::parse(snbt) else {
        return Vec::new();
    };
    list.0
        .iter()
        .map(|tag| match tag {
            hybrid_nbt::Tag::Compound(c) if c.is_empty() => hybrid_abi::item_stack::EMPTY,
            tag => conv.item(&hybrid_nbt::snbt::to_string(tag)),
        })
        .collect()
}
