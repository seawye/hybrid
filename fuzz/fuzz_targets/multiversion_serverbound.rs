//! Packets of clients of older versions (SEC-02): every supported version, translated to the
//! server's version and decoded there. The first two bytes choose the version and the state.

#![no_main]

use hybrid_multiversion::State;
use hybrid_protocol::sets::{ServerboundConfiguration, ServerboundLogin, ServerboundPlay};
use libfuzzer_sys::fuzz_target;

/// The server's decoder for what the translation produced.
fn decode(state: State, packet: &[u8]) {
    match state {
        State::Login => drop(ServerboundLogin::decode(packet)),
        State::Configuration => drop(ServerboundConfiguration::decode(packet)),
        State::Play => drop(ServerboundPlay::decode(packet)),
        _ => {}
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((adapter, state, packets)) = hybrid_fuzz::adapter(data) else {
        return;
    };
    let (mut half, _clientbound) = adapter.split();
    for packet in packets {
        // The server closes the connection at the first packet it cannot translate.
        let Ok(translated) = half.translate(packet) else {
            return;
        };
        if let Some(translated) = translated {
            decode(state, translated);
        }
        while let Some(added) = half.pending() {
            decode(state, added);
        }
    }
});
