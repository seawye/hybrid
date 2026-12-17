//! Packets too large to send (above the frame limits of the protocol). Vanilla leaves out the
//! chat packets it cannot encode (`Packet.isSkippable`) and closes the connection for any
//! other. With `security.degrade-oversized-packets` the others are left out as well, so the
//! receiver stays connected, and a menu's content goes again slot by slot.

use hybrid_protocol::Packet;
use hybrid_protocol::codec::{Decode, Reader};
use hybrid_protocol::frame::encode_body;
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
pub(crate) fn decide(body: &[u8], play: bool, degrade: bool) -> Oversized {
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
    log::warn!(
        "Left out packet {id:#04x} of {} bytes: too large to send (oversized items or block \
         entities)",
        body.len()
    );
    if play
        && id == cb::ContainerSetContent::ID
        && let Some(slots) = slot_by_slot(body)
    {
        return Oversized::Split(slots);
    }
    Oversized::Skip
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
    use hybrid_protocol::item::ItemStack;

    #[test]
    fn chat_is_always_left_out_and_the_rest_only_when_degrading() {
        let chat = encode_body(&cb::SystemChat {
            content: hybrid_protocol::text::Component::text("x"),
            overlay: false,
        });
        assert!(matches!(decide(&chat, true, false), Oversized::Skip));
        let content = encode_body(&cb::ContainerSetContent {
            container_id: 0,
            state_id: 3,
            items: vec![ItemStack::EMPTY; 46],
            carried: ItemStack::EMPTY,
        });
        assert!(matches!(decide(&content, true, false), Oversized::Close));
        match decide(&content, true, true) {
            Oversized::Split(bodies) => assert_eq!(bodies.len(), 47),
            _ => panic!("not split"),
        }
    }
}
