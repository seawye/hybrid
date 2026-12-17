//! The handshake as packet listeners see it for clients of older versions.

use hybrid_protocol::State;
use hybrid_protocol::tap::{PacketTap, Peer, Verdict};

/// The handshake of a client the multi-version layer translates reaches the listeners with the
/// server's protocol version: they see all its later packets in the server's version as well,
/// so a listener that reads packets by the client's version (`PacketEvents`) or translates them
/// itself (`ViaVersion`) treats it as a client of the server's version. A handshake they replace
/// keeps the client's real version; other clients' handshakes reach them unchanged.
#[cold]
pub(super) fn tap_handshake(
    tap: &PacketTap,
    peer: Peer,
    body: &[u8],
    accepted: &hybrid_multiversion::Accepted,
) -> Verdict<Vec<u8>> {
    let native = hybrid_protocol::PROTOCOL_VERSION;
    let Some(client) =
        handshake_protocol(body).filter(|p| *p != native && accepted.version(*p).is_some())
    else {
        return tap.serverbound(peer, State::Handshake, body);
    };
    let Some(view) = with_protocol(body, native) else {
        return tap.serverbound(peer, State::Handshake, body);
    };
    match tap.serverbound(peer, State::Handshake, &view) {
        Verdict::Replace(b) if b == view => Verdict::Pass,
        Verdict::Replace(b) if handshake_protocol(&b) == Some(native) => {
            with_protocol(&b, client).map_or(Verdict::Replace(b), Verdict::Replace)
        }
        other => other,
    }
}

/// The protocol version of a handshake body (`id` + fields).
pub(super) fn handshake_protocol(body: &[u8]) -> Option<i32> {
    let mut r = hybrid_protocol::Reader::new(body);
    r.varint().ok()?;
    r.varint().ok()
}

/// A handshake body with another protocol version.
fn with_protocol(body: &[u8], protocol: i32) -> Option<Vec<u8>> {
    let mut r = hybrid_protocol::Reader::new(body);
    let id = r.varint().ok()?;
    r.varint().ok()?;
    let mut out = Vec::with_capacity(body.len().saturating_add(5));
    hybrid_protocol::codec::write_varint(&mut out, id);
    hybrid_protocol::codec::write_varint(&mut out, protocol);
    out.extend_from_slice(r.take_rest());
    Some(out)
}
