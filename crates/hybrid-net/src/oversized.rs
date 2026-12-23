//! Packets too large to send (above the frame limits of the protocol). Vanilla leaves out the
//! chat packets it cannot encode (`Packet.isSkippable`) and closes the connection for any
//! other. With `security.degrade-oversized-packets` the others are left out as well, so the
//! receiver stays connected, and a menu's content goes again slot by slot. It also leaves out
//! large item data of entities that would fill the outbound queue at once ([`without_large`]).

use hybrid_base::log_limit::LogLimit;
use hybrid_protocol::Packet;
use hybrid_protocol::codec::{Decode, Reader};
use hybrid_protocol::frame::{encode_body, for_each_body};
use hybrid_protocol::packets::play::clientbound as cb;

/// What happens to a packet body that could not be framed.
pub(crate) enum Oversized {
    /// Left out; the connection stays open.
    Skip,
    /// Sent as these smaller bodies instead (each left out in turn if still too large).
    Split(Vec<Vec<u8>>),
    /// The connection closes (Vanilla).
    Close,
}

/// `isSkippable` packets of the play state.
fn skippable(id: i32) -> bool {
    id == cb::SystemChat::ID
        || id == cb::PlayerChat::ID
        || id == cb::DisguisedChat::ID
        || id == cb::PlayerCombatKill::ID
        || id == cb::TagQuery::ID
}

/// Decides about `body` (a packet of the current version) that could not be framed; `play`:
/// the connection is in the play state, `degrade`: `degrade-oversized-packets`.
pub(crate) fn decide(body: &[u8], play: bool, degrade: bool, warnings: &mut LogLimit) -> Oversized {
    let id = Reader::new(body).varint().unwrap_or(-1);
    if play && skippable(id) {
        log::debug!(
            "Left out packet {id:#04x} of {} bytes: too large to send",
            body.len()
        );
        return Oversized::Skip;
    }
    if !degrade {
        return Oversized::Close;
    }
    warnings.warn(
        "Left out packets: too large to send",
        format_args!(
            "Left out packet {id:#04x} of {} bytes: too large to send (oversized items or block \
             entities)",
            body.len()
        ),
    );
    if play
        && id == cb::ContainerSetContent::ID
        && let Some(slots) = slot_by_slot(body)
    {
        return Oversized::Split(slots);
    }
    Oversized::Skip
}

/// Entity data and equipment from this size on may be left out of a full queue. Without items
/// that hold others or long books none gets this large.
pub(crate) const LARGE: usize = 64 << 10;

/// Whether `body` is entity data or equipment with large items: what a client that lacks it
/// shows without the item, until it sees the entity again.
pub(crate) fn large_items(body: &[u8]) -> bool {
    if body.len() < LARGE {
        return false;
    }
    let id = Reader::new(body).varint().unwrap_or(-1);
    id == cb::SetEntityData::ID || id == cb::SetEquipment::ID
}

/// The frames of a batch without the large item data ([`large_items`]) that does not fit into
/// `room` bytes, and how many were left out; `None` if nothing was.
pub(crate) fn without_large(
    frames: &[u8],
    threshold: Option<usize>,
    room: usize,
) -> Option<(Vec<u8>, usize)> {
    let mut left_out = 0usize;
    let mut out = Vec::with_capacity(frames.len().min(room));
    let mut rest = Reader::new(frames);
    while rest.remaining() > 0 {
        let all = rest.rest();
        let len = usize::try_from(rest.varint().ok()?).ok()?;
        rest.skip(len).ok()?;
        let frame = all.get(..all.len().checked_sub(rest.remaining())?)?;
        if frame.len() >= LARGE && out.len().saturating_add(frame.len()) > room {
            let mut large = false;
            for_each_body(frame, threshold, |body| {
                large = large_items(body);
                Ok(true)
            })
            .ok()?;
            if large {
                left_out = left_out.saturating_add(1);
                continue;
            }
        }
        out.extend_from_slice(frame);
    }
    (left_out > 0).then_some((out, left_out))
}

/// A `container_set_content` body as one `container_set_slot` per slot and the carried stack
/// as `set_cursor_item`.
fn slot_by_slot(body: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut r = Reader::new(body);
    r.varint().ok()?;
    let content = cb::ContainerSetContent::decode(&mut r).ok()?;
    let mut out = Vec::with_capacity(content.items.len().saturating_add(1));
    for (slot, item) in content.items.into_iter().enumerate() {
        out.push(encode_body(&cb::ContainerSetSlot {
            container_id: content.container_id,
            state_id: content.state_id,
            slot: i16::try_from(slot).ok()?,
            item,
        }));
    }
    out.push(encode_body(&cb::SetCursorItem {
        item: content.carried,
    }));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_protocol::compress::Codec;
    use hybrid_protocol::frame::encode_frame;
    use hybrid_protocol::item::ItemStack;

    /// The large item data of a batch that does not fit is left out, the other packets stay.
    #[test]
    fn a_batch_loses_its_large_items_first() {
        let data = |id: i32, len: usize| {
            encode_body(&cb::SetEntityData {
                entity_id: id,
                items: hybrid_protocol::types::RawBytes(vec![7; len]),
            })
        };
        for threshold in [None, Some(256)] {
            let mut frames = Vec::new();
            let mut codec = Codec::default();
            for body in [data(1, 90_000), data(2, 10), data(3, 90_000), data(4, 10)] {
                assert!(encode_frame(&body, threshold, &mut codec, &mut frames).is_ok());
            }
            let ids = |frames: &[u8]| {
                let mut ids = Vec::new();
                let _ = for_each_body(frames, threshold, |body| {
                    let mut r = Reader::new(body);
                    ids.push((r.varint()?, r.varint()?).1);
                    Ok(true)
                });
                ids
            };
            assert_eq!(ids(&frames), [1, 2, 3, 4]);
            if threshold.is_some() {
                // Compressed well: small frames need no room.
                assert!(without_large(&frames, threshold, 0).is_none());
            } else {
                let (kept, n) = without_large(&frames, threshold, 100_000).unwrap_or_default();
                assert_eq!((ids(&kept), n), (vec![1, 2, 4], 1));
                assert!(without_large(&frames, threshold, 200_000).is_none());
            }
        }
    }

    #[test]
    fn chat_is_always_left_out_and_the_rest_only_when_degrading() {
        let chat = encode_body(&cb::SystemChat {
            content: hybrid_protocol::text::Component::text("x"),
            overlay: false,
        });
        assert!(matches!(
            decide(&chat, true, false, &mut LogLimit::default()),
            Oversized::Skip
        ));
        let content = encode_body(&cb::ContainerSetContent {
            container_id: 0,
            state_id: 3,
            items: vec![ItemStack::EMPTY; 46],
            carried: ItemStack::EMPTY,
        });
        assert!(matches!(
            decide(&content, true, false, &mut LogLimit::default()),
            Oversized::Close
        ));
        match decide(&content, true, true, &mut LogLimit::default()) {
            Oversized::Split(bodies) => assert_eq!(bodies.len(), 47),
            _ => panic!("not split"),
        }
    }
}
