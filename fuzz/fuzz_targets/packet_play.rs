//! Serverbound play packets (SEC-02, SEC-05, SEC-06): every implemented decoder of the state,
//! selected by the packet id at the start of the input, with the registries of a running server.

#![no_main]

use hybrid_protocol::sets::ServerboundPlay;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    hybrid_fuzz::install();
    if let Ok(packet) = ServerboundPlay::decode(data) {
        let _ = (packet.cost(), packet.name());
    }
});
