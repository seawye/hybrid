use super::*;
use hybrid_protocol::tap::{Interceptor, Mask, Stage};
use std::sync::Mutex;

/// Records the protocol of the handshakes it sees and replaces them when asked to.
#[derive(Default)]
struct Listener {
    seen: Mutex<Vec<i32>>,
    replace: bool,
}

impl Interceptor for Listener {
    fn broadcast(&self, _: State, _: i32, _: &[u8]) -> Verdict<Vec<u8>> {
        Verdict::Pass
    }

    fn clientbound(&self, _: Peer, _: State, _: i32, _: &[u8]) -> Verdict<Vec<u8>> {
        Verdict::Pass
    }

    fn serverbound(&self, _: Peer, _: State, _: i32, body: &[u8]) -> Verdict<Vec<u8>> {
        if let (Ok(mut seen), Some(p)) = (self.seen.lock(), handshake_protocol(body)) {
            seen.push(p);
        }
        if self.replace {
            let mut b = body.to_vec();
            b.push(0);
            Verdict::Replace(b)
        } else {
            Verdict::Pass
        }
    }
}

fn tapped(listener: &Arc<Listener>) -> PacketTap {
    let tap = PacketTap::new();
    let interceptor: Arc<dyn Interceptor> = listener.clone();
    tap.install(interceptor);
    let mut mask = Mask::default();
    mask.set_all(Stage::Serverbound, State::Handshake);
    tap.store(&mask);
    tap
}

fn handshake(protocol: i32) -> Vec<u8> {
    let mut b = vec![0];
    hybrid_protocol::codec::write_varint(&mut b, protocol);
    b.extend_from_slice(&[
        9, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0x63, 0xdd, 2,
    ]);
    b
}

#[test]
fn listeners_see_translated_clients_with_the_servers_version() {
    let native = hybrid_protocol::PROTOCOL_VERSION;
    let accepted = hybrid_multiversion::Accepted::all();
    let Some(old) = accepted.versions().first().map(|v| v.protocol) else {
        return;
    };
    let listener = Arc::new(Listener::default());
    let tap = tapped(&listener);
    let peer = Peer::default();
    assert_eq!(
        tap_in(&tap, peer, State::Handshake, &handshake(old), &accepted),
        Verdict::Pass
    );
    // A version the server does not translate reaches them as it is.
    assert_eq!(
        tap_in(&tap, peer, State::Handshake, &handshake(5), &accepted),
        Verdict::Pass
    );
    assert_eq!(
        listener.seen.lock().map(|s| s.clone()).ok(),
        Some(vec![native, 5])
    );

    // A handshake they replace keeps the client's version.
    let replacing = Arc::new(Listener {
        replace: true,
        ..Listener::default()
    });
    let tap = tapped(&replacing);
    let mut expected = handshake(old);
    expected.push(0);
    assert_eq!(
        tap_in(&tap, peer, State::Handshake, &handshake(old), &accepted),
        Verdict::Replace(expected)
    );
}
