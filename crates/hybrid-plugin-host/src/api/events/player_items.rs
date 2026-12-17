//! The typed records of the player events of events 1.30 that hand over item stacks, from the
//! generic record:
//! - `PLAYER_EDIT_BOOK`: `player` the player, `value` the book's slot, `other_item` the book
//!   before, `item` the new book, `flags` bit 1 signing (in and out); `item_out` a new book
//!   (an SNBT list of one stack).
//! - `PLAYER_HARVEST_BLOCK`: `world`, `player`, `pos` the block, `cause` the hand, `item` the
//!   harvest as an SNBT list (`item_out` a new one).
//! - `PLAYER_ITEM_FRAME_CHANGE`: `player`, `entity` the frame, `cause` the action, `item` the
//!   stack (`item_out` a new one to put in, an SNBT list of one stack).
//! - `PLAYER_PICK_BLOCK` and `PLAYER_PICK_ENTITY`: `world`, `player`, `pos` the block or
//!   `other` the entity, `item` the stack, `flags` bit 1 include data, `value` the target slot
//!   and `extra` the source slot (in and out).

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{BlockPos, Items, Uuid};

use super::convert::Conv;
use crate::events::bus::{Handlers, record};
use crate::events::{GameEvent, TextSlot};

fn u(id: u128) -> Uuid {
    Uuid::from_u128(id)
}

/// Builds the record of `e.kind` when it is one of these events, runs `h` on it and takes back
/// the handlers' changes; passes the other kinds on.
pub(crate) fn fire(
    e: &mut GameEvent<'_>,
    _text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let player = u(e.player);
    match e.kind {
        event::PLAYER_EDIT_BOOK => {
            let (previous, book, slot) = (
                conv.item(e.other_item),
                conv.item(e.item),
                conv.items_slot(),
            );
            let r = record!(
                h,
                c,
                event::PLAYER_EDIT_BOOK,
                ev::EditBookEvent {
                    player,
                    slot: u32::try_from(e.value).unwrap_or(0),
                    previous,
                    book,
                    signing: e.flags & 1,
                    book_out: slot.record()
                }
            );
            e.flags = (e.flags & !1) | u32::from(r.signing != 0);
            if let Some(list) = slot.take() {
                e.item_out = Some(list);
            }
        }
        event::PLAYER_HARVEST_BLOCK => {
            let (world, drops, slot) = (conv.world(e.world), conv.items(e.item), conv.items_slot());
            let [x, y, z] = e.pos;
            record!(
                h,
                c,
                event::PLAYER_HARVEST_BLOCK,
                ev::HarvestBlockEvent {
                    world,
                    player,
                    pos: BlockPos { x, y, z },
                    hand: e.cause,
                    drops: Items::new(&drops),
                    drops_out: slot.record()
                }
            );
            if let Some(list) = slot.take() {
                e.item_out = Some(list);
            }
        }
        event::PLAYER_ITEM_FRAME_CHANGE => {
            let (item, slot) = (conv.item(e.item), conv.items_slot());
            record!(
                h,
                c,
                event::PLAYER_ITEM_FRAME_CHANGE,
                ev::ItemFrameChangeEvent {
                    player,
                    frame: u(e.entity),
                    action: e.cause,
                    item,
                    item_out: slot.record()
                }
            );
            if let Some(list) = slot.take() {
                e.item_out = Some(list);
            }
        }
        event::PLAYER_PICK_BLOCK | event::PLAYER_PICK_ENTITY => {
            let (world, item) = (conv.world(e.world), conv.item(e.item));
            let [x, y, z] = e.pos;
            let r = record!(
                h,
                c,
                e.kind,
                ev::PickItemEvent {
                    world,
                    player,
                    pos: BlockPos { x, y, z },
                    entity: u(e.other),
                    item,
                    include_data: e.flags & 1,
                    target_slot: i32::try_from(e.value).unwrap_or(0),
                    source_slot: i32::try_from(e.extra).unwrap_or(-1)
                }
            );
            e.value = i64::from(r.target_slot);
            e.extra = i64::from(r.source_slot);
        }
        _ => super::gameplay::fire(e, c, conv, h),
    }
}
